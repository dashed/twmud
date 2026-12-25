//! Skills that somebody uses: the line that they type, whether they may, the draw, what it costs
//! and all that comes of it, with the server's own functions beside `game::skills::feats`.

use std::collections::BTreeMap;
use std::panic::{AssertUnwindSafe, catch_unwind};

use conformance::places::Lowest;
use conformance::spells::{
    At, BareHands, Body, Event, Grown, KINDS, Kinds, Person, Place, Scene, Seen, Shield, Thing,
};
use conformance::world::NOW;
use ephyra::Source;
use game::class::{Class, Levels};
use game::effects::change::Change;
use game::effects::lasting::Hands;
use game::skills::feats::{Choice, Feat, Whom, feat};
use game::skills::{Known, NOBODY, Refusal, Skill, Targets};
use game::telling::Line;
use game::world::code::Sector;
use game::world::flags::{AffectFlags, Immunities, MoreAffectFlags, RoomFlags};
use game::world::live::{Conditions, Slot, World};
use game::world::number::ItemNumber;
use game::world::template::Immunity;
use rules::position::Position;

use crate::spells::{change, classes, person, rarely, read_in, rig};
use crate::{cover, reaches};

/// What somebody can type to use a skill, or to fight.
struct Typed {
    command: &'static str,
    /// Which skill it needs. `hit` needs none, and whoever types it knows one of these by accident.
    skill: Skill,
    /// It is for somebody whom they name, or whom they fight already.
    is_for_another: bool,
    choice: Option<&'static Choice>,
    /// All that somebody can read of it, or as much of a text as is no other's.
    texts: Vec<&'static str>,
}

/// All that are in the table, and all that begin a fight or turn one around.
fn all_typed() -> Vec<Typed> {
    let of_the_table = game::commands::Command::all().filter_map(|command| {
        let skill = Skill::of(command)?;
        let feat = feat(skill)?;
        Some(Typed {
            command: command.name(),
            skill,
            is_for_another: feat.whom == Whom::Named,
            choice: feat.choice.as_ref(),
            texts: texts_of(feat),
        })
    });
    let others = ATTACKS
        .iter()
        .map(|(command, skill, is_for_another, texts)| Typed {
            command: *command,
            skill: *skill,
            is_for_another: *is_for_another,
            choice: None,
            texts: texts.to_vec(),
        });
    of_the_table.chain(others).collect()
}

/// Of [`all_typed`], those that are no entry of a table in the game, with what is read of each as it
/// stands in the server.
const ATTACKS: [(&str, Skill, bool, &[&str]); 11] = [
    (
        "hit",
        Skill::Kick,
        true,
        &[
            "Maybe you should get on your feet first.",
            "You feel too peaceful to contemplate violence.\n\r",
            "Hit who?\n\r",
            "They aren't here.\n\r",
            "You hit yourself..OUCH!.\n\r",
            "I'm sorry...you can not hit that player.\n\r",
            "$N is just such a good friend, you simply can't hit $M.",
            "You do the best you can!\n\r",
        ],
    ),
    (
        "assist",
        Skill::Kick,
        true,
        &[
            "No one should need assistance here.\n\r",
            "Who do you want to assist?\n\r",
            "Oh, by all means, help yourself...\n\r",
            "That would be counterproductive?\n\r",
            "You have your hands full right now\n\r",
            "You can't get close enough to them to assist!\n\r",
            "But $E's not fighting anyone.",
            "You're not allowed to kill that person.\n\r",
        ],
    ),
    (
        "rescue",
        Skill::Rescue,
        true,
        &[
            "How can you rescue someone you are trying to kill?\n\r",
            "$CwYou can't get close enough to them to rescue!\n\r",
            "But nobody is fighting $M?",
            "You don't have enough mobility to attempt a rescue.",
            "$CYYou try to rescue $N but fail utterly.",
            "$CGBanzai!$Cw To the rescue...$CN\n\r",
            "$Cg$n $CGheroically rescues $Cg$N.$CN",
        ],
    ),
    (
        "taunt",
        Skill::Taunt,
        true,
        &[
            "How can you taunt someone you are trying to kill?\n\r",
            "$CwYou can't get close enough for them to hear you!\n\r",
            "But nobody is fighting $M?",
            "You don't have enough energy to taunt them",
            "$CYYou try to rescue $N but fail utterly.",
            "$CGBanzai!$Cw To the rescue...$CN\n\r",
        ],
    ),
    (
        "hrescue",
        Skill::HeroicRescue,
        false,
        &[
            "But there is no battle here!?!?\n\r",
            "You are too low on mobility to attempt a rescue.\n\r",
            "You try to plow your way to the front of the battle but stumble.\n\r",
            "You heroically leap to the front of the battle!\n\r",
            "You rescue $N!",
        ],
    ),
    (
        "divert",
        Skill::Divert,
        true,
        &[
            "You have to be fighting someone to divert them!",
            "$CgHey, no diverting to players!!!\n\r",
            "You can't make someone fight themselves!",
            "$CYThey can't fight someone on a horse!\n\r",
            "$CYThere are too many people watching you!\n\r",
            "$CYThey can't fight anyone else!\n\r",
            "$CGYaa!$Cw they fell for it!$CN\n\r",
            "$CYYou try to divert the fight to $N but fail utterly.",
        ],
    ),
    (
        "backstab",
        Skill::Backstab,
        true,
        &[
            "There's no way to reach that back while you're fighting!\n\r",
            "You're too busy to backstab.\n\r",
            "You are too low on movement to sneak up and backstab.\n\r",
            "You poke him in the ribs with your finger.\n\r",
            "You couldn't possibly sneak up on someone while riding this beast!\n\r",
            "You can't possibly jump over their mount and backstab!\n\r",
            "You can't get close enough to them to backstab!\n\r",
            "Only piercing or stabbing weapons can be used to backstab.\n\r",
            "$N is infuriated by your attack and turns to face you!",
        ],
    ),
    (
        "circle",
        Skill::Circle,
        true,
        &[
            "$E's paying far too much attention to you.",
            "You would be better off to backstab first.\n\r",
            "You are too low on movement to circle around for another backstab.\n\r",
            "You circle around behind $N for a backstab...",
            "$N is infuriated by your attack and turns to face you!",
        ],
    ),
    (
        "flail",
        Skill::Flail,
        false,
        &[
            "You swing around with your fingers extended...tickle, tickle\n\r",
            "You must have a proper weapon equipped to flail.\n\r",
            "Everyone around you gasp in pain from your insane flail!",
            "Your a bit dizzy now.",
        ],
    ),
    (
        "brainstorm",
        Skill::Brainstorm,
        false,
        &[
            "$n closes $s eyes and musters a blast of enormous psychic energy...",
            "Your head throbs painfully for a moment.",
        ],
    ),
    (
        "explode",
        Skill::Explode,
        false,
        &[
            "Pieces of $n's body fly around the room!",
            "You hear the sound of exploding flesh nearby.",
            "\n\rYou are hurt from the effort of exploding yourself.\n\r",
        ],
    ),
];

/// They know this skill, have the class and the level for it, the mana and the peace of mind, or
/// one of these is missing. Some are monsters, which have no class, and many of these know nothing.
/// Some are players in the shape of a monster.
pub(super) fn user(g: &mut Source, skill: Skill) -> Person {
    let mut user = Person {
        body: Body::Player,
        follows: None,
        flees: false,
        avenged: false,
        hit_points: 100_000,
        classes: classes(g),
        ..person(g, &[])
    };
    user.affected = AffectFlags::default();
    let percent = *g.weighted(&[(8, 100), (6, 50), (2, 1), (1, 0)]);
    user.knows = vec![(skill, percent)];
    let terms = skill.terms();
    let least = |class: &Class| terms.levels.of(*class);
    let able: Vec<Class> = Class::ALL
        .into_iter()
        .filter(|c| least(c) != NOBODY)
        .collect();
    if !able.is_empty() && !rarely(g, 12) {
        let class = *g.pick(&able);
        user.is_also(class, user.classes.levels.of(class).max(least(&class)));
    }
    // From 50 on they grow two.
    if skill == Skill::Limb && g.bool() {
        user.classes.levels.0[Class::Shifter as usize] = g.int(48..=51);
    }
    let price = i16::try_from(terms.mana).unwrap();
    user.mana = *g.weighted(&[(10, 200), (2, price), (1, price - 1)]);
    user.moves = *g.weighted(&[(6, 100), (3, 300), (1, 10), (1, 9), (1, 0)]);
    let full = |g: &mut Source| *g.weighted(&[(12, 20), (2, -1), (1, 0)]);
    let drunk = *g.weighted(&[(6, 0), (2, 7), (1, 8), (1, -1)]);
    user.conditions = Conditions::new(drunk, full(g), full(g));
    user.position = *g.weighted(&[
        (12, Position::Standing),
        (1, Position::Sitting),
        (1, Position::Resting),
        (1, Position::Sleeping),
    ]);
    for (flag, one_in) in [
        (AffectFlags::HIDE, 8),
        (AffectFlags::SNEAK, 8),
        (AffectFlags::FLYING, 8),
        (AffectFlags::INVISIBLE, 8),
        (AffectFlags::ILLUSION, 8),
        (AffectFlags::GREAT_SIGHT, 8),
        (AffectFlags::MEDITATE, 5),
        (AffectFlags::BERSERK, 8),
        (AffectFlags::BLIND, 20),
        (AffectFlags::PARALYSIS, 40),
        (AffectFlags::CHARM, 40),
    ] {
        if rarely(g, one_in) {
            user.affected = user.affected.with(flag);
        }
    }
    if rarely(g, 6) {
        user.more = user.more.with(MoreAffectFlags::TOLERANCE);
    }
    if rarely(g, 5) {
        let (kind, ..) = *g.pick(&KINDS);
        user = user.of_kind(kind);
        if rarely(g, 3) {
            user.knows.clear();
        }
    } else if rarely(g, 5) {
        let (kind, ..) = *g.pick(&KINDS);
        user = user.in_shape_of(kind);
    }
    user
}

/// What this skill makes of the body of a shifter, for as long as there is mana for it. The newest
/// is the last one.
fn grown(g: &mut Source, skill: Skill) -> Vec<Grown> {
    let some = |on, by, AffectFlags(flags), mana, hands| Grown {
        skill,
        change: Change {
            on,
            by,
            flags: flags.cast_signed(),
        },
        mana,
        hands,
    };
    let none = AffectFlags::default();
    let hands = [Hands::Hammers, Hands::Blades, Hands::Lances, Hands::Claws];
    let hands = Some(*g.pick(&hands));
    match skill {
        Skill::ChameleonSkin => vec![some(0, 0, AffectFlags::HIDE, 5, None)],
        Skill::Plate => vec![some(17, -50, none, 5, None)],
        Skill::Limb => vec![some(0, 0, none, 5, None)],
        Skill::Form => vec![some(41, 3, none, 3, hands), some(40, 3, none, 2, hands)],
        _ => Vec::new(),
    }
}

/// What the first one carries, and has on in some of all places.
fn things(g: &mut Source) -> Vec<Thing> {
    let mut places = vec![At::Carried(0); g.int(0..3usize)];
    for slot in Slot::ALL {
        if rarely(g, 3) {
            places.push(At::Worn(0, slot));
        }
    }
    let new = |at| Thing::new(at, ItemNumber(*g.pick(&[3022, 3042, 3050, 3052])));
    places.into_iter().map(new).collect()
}

/// What an item can do for a skill: `APPLY_*` in structs.h.
fn is_changed_by(skill: Skill) -> Option<i8> {
    match skill {
        Skill::Sneak => Some(34),
        Skill::Hide => Some(35),
        Skill::Thrust => Some(72),
        Skill::Blast => Some(78),
        _ => None,
    }
}

/// How hard somebody strikes, and what they hold.
fn armed(g: &mut Source, who: usize, person: &mut Person) -> Option<Thing> {
    // One of a kind has the hands of its kind.
    if matches!(person.body, Body::Player | Body::Monster) {
        person.hands = BareHands {
            dice: g.int(0..4),
            sides: g.int(0..7),
            bonus: *g.weighted(&[(3, 0), (1, 5), (1, -9)]),
        };
    }
    // A sword, or a bag, which is no weapon.
    let number = *g.weighted(&[(3, Some(3022)), (1, Some(3032)), (3, None)]);
    let mut held = Thing::new(At::Worn(who, Slot::Wielded), ItemNumber(number?));
    held.values = [0, g.int(1..4), g.int(1..9), g.int(0..14)];
    Some(held)
}

/// Whoever uses the skill, who else is there, and what they type.
fn scene(g: &mut Source, typed: &Typed) -> (Scene, String, u64) {
    let skill = typed.skill;
    let mut people = vec![user(g, skill)];
    for _ in 0..*g.weighted(&[(1, 0), (3, 1), (2, 3), (1, 7)]) {
        let mut other = person(g, &people);
        other.hit_points = other.hit_points.max(1);
        if rarely(g, 6) {
            other.affected = other.affected.with(AffectFlags::FLYING);
        }
        if rarely(g, 5) {
            other.position = Position::Sleeping;
        }
        // Hardly any player may attack another one.
        if skill.terms().targets.has(Targets::VIOLENT) && !rarely(g, 5) {
            other.body = Body::Monster;
        }
        if skill == Skill::Gouge && rarely(g, 3) {
            other.knows.push((Skill::BlindFighting, *g.pick(&[100, 1])));
        }
        // No monster has power over a god.
        other.is_god &= other.body != Body::Monster;
        people.push(other);
    }
    for person in &mut people {
        person.shield = *g.weighted(&[(6, Shield::None), (1, Shield::Rocks), (1, Shield::Kills)]);
    }
    let held = people.iter_mut().enumerate();
    let things = held.filter_map(|(who, person)| armed(g, who, person));
    let mut things: Vec<Thing> = things.collect();
    if rarely(g, 3) || skill == Skill::ShieldPunch && !rarely(g, 5) {
        let mut shield = Thing::new(At::Worn(0, Slot::Shield), ItemNumber(3042));
        shield.values = [g.int(0..9), 0, 0, 0];
        things.push(shield);
    }
    // Or the user has on, and carries, more than a weapon.
    if !skill.terms().targets.has(Targets::VIOLENT) && g.bool() {
        things.retain(|held| !matches!(held.at, At::Worn(0, _)));
        things.append(&mut self::things(g));
    }
    // A monster that knows nothing at all does not know it better by an item.
    if let Some(on) = is_changed_by(skill)
        && rarely(g, 3)
    {
        let by = *g.pick(&[20, 5, -20]);
        people[0].under.push((Skill::Bless, 9, change(on, by, 0)));
    }
    // What this skill gives, and what others give that comes to the same.
    let given = [
        (Skill::Adrenalize, change(40, 5, 0)),
        (Skill::SpellShield, change(26, Immunities::FIRE.0.into(), 0)),
        (Skill::ChameleonSkin, change(0, 0, AffectFlags::HIDE.0)),
        (Skill::Fly, change(0, 0, AffectFlags::FLYING.0)),
        (Skill::Invisibility, change(0, 0, AffectFlags::INVISIBLE.0)),
        (Skill::GreatSight, change(0, 0, AffectFlags::GREAT_SIGHT.0)),
        (Skill::Wings, change(0, 0, AffectFlags::FLYING.0)),
        (Skill::Gills, change(0, 0, AffectFlags::WATERBREATH.0)),
    ];
    for person in &mut people {
        let own = given.iter().filter(|(of, _)| *of == skill);
        let some = match rarely(g, 4) {
            true => vec![*g.pick(&given)],
            false if rarely(g, 4) => own.copied().collect(),
            false => Vec::new(),
        };
        for (of, change) in some {
            person.under.push((of, g.int(1..9), change));
        }
        if rarely(g, 4) {
            person.grown = grown(g, skill);
        }
        // The server forgets that a skill gave somebody a flag when an effect ends that gave it as
        // well. `game` does not (compat/README.md).
        let under = person.under.iter().map(|(_, _, change)| change);
        for change in under.chain(person.grown.iter().map(|grown| &grown.change)) {
            let flags = AffectFlags(change.flags.cast_unsigned());
            person.affected = person.affected.without(flags);
        }
    }
    let here: Vec<usize> = (1..people.len())
        .filter(|other| people[*other].place == Place::Here)
        .collect();
    if people.len() > 1 && rarely(g, 2) {
        people[0].fights = Some(g.int(1..people.len()));
    } else if !here.is_empty() && rarely(g, 4) {
        people[0].rides = Some(*g.pick(&here));
    }
    others_fight(g, skill, &mut people, &here);
    let named = match g.weighted(&[(5, 0), (2, 1), (1, 2), (1, 3), (1, 4)]) {
        0 => format!("person{}", here.first().unwrap_or(&0)),
        1 => "self".to_owned(),
        2 => "2.person1".to_owned(),
        3 => "person2".to_owned(),
        _ => "nobody".to_owned(),
    };
    let name = match typed.is_for_another {
        true if !rarely(g, 5) => named,
        false if rarely(g, 8) => named,
        // What can be made of hands, in all ways to write it, and what cannot.
        _ if typed.choice.is_some() => g
            .weighted(&[
                (2, ""),
                (4, "hammers"),
                (4, "blades"),
                (4, "lances"),
                (4, "claws"),
                (1, "ha"),
                (1, "h"),
                (1, "B"),
                (1, "LANces"),
                (1, " cl"),
                (1, "help"),
                (1, "helpful"),
                (1, "clawsx"),
                (1, "claws now"),
                (1, "the claws"),
                (1, "axe"),
            ])
            .to_string(),
        _ => String::new(),
    };
    let scene = Scene {
        sector: *g.weighted(&[(4, Sector::Field), (1, Sector::Underwater)]),
        flags: *g.weighted(&[
            (12, RoomFlags::default()),
            (3, RoomFlags::INDOORS),
            (1, RoomFlags::PEACEFUL),
        ]),
        sky: 0,
        sun: g.int(0..4),
        is_dark: rarely(g, 10),
        people,
        things,
        kinds: Kinds::Some,
    };
    let line = format!("{} {name}", typed.command);
    (scene, line, g.int(0..u64::MAX))
}

/// Some of those who are here fight already, often the same one, or are in the group of the first.
/// Two who fight each other may hold one another, and somebody may sit on another one.
fn others_fight(g: &mut Source, skill: Skill, people: &mut [Person], here: &[usize]) {
    if here.is_empty() || rarely(g, 3) {
        return;
    }
    let is_about_holding = [Skill::Bind, Skill::Contract].contains(&skill);
    let is_together = rarely(g, 2);
    let most_wanted = g.int(0..people.len());
    for who in here {
        if is_together && g.bool() {
            people[*who].follows = Some(0);
            for one in [0, *who] {
                people[one].affected = people[one].affected.with(AffectFlags::GROUP);
            }
        }
        let whom = match rarely(g, 3) {
            true => g.int(0..people.len()),
            false => most_wanted,
        };
        if whom != *who && !rarely(g, 4) && people[*who].hit_points > 0 {
            people[*who].fights = Some(whom);
        }
    }
    if is_about_holding && people[here[0]].hit_points > 0 {
        people[0].fights = Some(here[0]);
        people[here[0]].fights = Some(0);
    }
    let mut is_busy = vec![false; people.len()];
    for who in 0..people.len() {
        let Some(whom) = people[who].fights else {
            continue;
        };
        let is_mutual = people[whom].fights == Some(who);
        if is_mutual && !is_busy[who] && !is_busy[whom] && (is_about_holding || rarely(g, 3)) {
            // Of the two, the one who holds the other.
            let who = *g.pick(&[who, whom]);
            people[who].holds = true;
            (is_busy[who], is_busy[whom]) = (true, true);
        }
    }
    let is_free = |people: &[Person], who: usize| {
        people[who].rides.is_none() && people.iter().all(|one| one.rides != Some(who))
    };
    if here.len() > 1 && rarely(g, 4) {
        let [rider, mount] = [here[0], here[1]];
        if is_free(people, rider) && is_free(people, mount) {
            people[rider].rides = Some(mount);
        }
    }
}

/// A monster that fights begins to know some skills, the better the higher its level is, and it
/// knows no more than 255 percent of one. Before patch 0223 it began at 0 again there: a monster of
/// level 62 knew 2 percent, where one of level 61 knew 254.
#[test]
fn a_fight_teaches_a_monster_its_moves() {
    const LEARNS: [Skill; 4] = [Skill::Berserk, Skill::Bash, Skill::Disarm, Skill::Kick];
    let outcomes = ["armed", "more than there can be"];
    let fight = |g: &mut Source| {
        let mut fighter = person(g, &[]);
        fighter.body = Body::Monster;
        fighter.is_god = false;
        fighter.affected = AffectFlags::default();
        fighter.under.clear();
        fighter.hit_points = 100;
        let level: u8 = g.int(1..=125);
        fighter.classes.levels = Levels::default();
        fighter.classes.levels.0[Class::Warrior as usize] = level;
        let sword = Thing::new(At::Worn(0, Slot::Wielded), ItemNumber(3022));
        let scene = Scene {
            sector: Sector::Field,
            flags: RoomFlags::default(),
            sky: 0,
            sun: 1,
            is_dark: false,
            people: vec![fighter.clone(), fighter],
            things: g.bool().then_some(sword).into_iter().collect(),
            kinds: Kinds::Some,
        };
        (scene, level, g.int(0..u64::MAX))
    };
    let mut server = rig();
    reaches(&outcomes, 500, fight, |(scene, level, seed)| {
        scene.enter(&mut server);
        server.tell(&format!("seed {seed}"));
        let lines = server.lines("learns 0 1");
        let theirs = lines.last().unwrap().strip_prefix("learned ").unwrap();

        let is_armed = !scene.things.is_empty();
        let mut world = World::new(Kinds::Some.known().clone());
        let id = world.new_monster(KINDS[0].0, NOW, &mut Lowest).unwrap();
        for which in LEARNS {
            assert_eq!(world.skill_of(id, which), Some(0));
            let unarmed = which == Skill::Disarm && !is_armed;
            let percent = i32::from(level) * 4 + if unarmed { 60 } else { 10 };
            cover(percent > 255, "more than there can be");
            world.gets_skill(id, which, Known::percent(percent));
            // Nobody is taught twice.
            world.gets_skill(id, which, Known::percent(1));
        }
        let ours = LEARNS.map(|which| world.skill_of(id, which).unwrap().to_string());
        assert_eq!(ours.join(" "), theirs, "level {level}, armed: {is_armed}");
        cover(is_armed, "armed");
    });
}

/// Whoever is berserk hits harder if they have a list of what they can do: a player, also in the shape
/// of a monster, and a monster that went berserk in a fight, since it learned that there. Another
/// monster does not, whatever makes it berserk.
#[test]
fn whoever_has_learned_something_rages() {
    const WHO: [&str; 4] = [
        "a player",
        "a player in a shape",
        "a monster that went berserk in a fight",
        "a monster that knows nothing",
    ];
    let blow = |g: &mut Source| {
        let mut one = person(g, &[]);
        one.body = Body::Player;
        one.under.clear();
        one.affected = AffectFlags::default().with(AffectFlags::BERSERK);
        one.knows = vec![(Skill::Berserk, g.int(1..=100))];
        let (kind, ..) = *g.pick(&KINDS);
        let which = g.int(0..WHO.len());
        let mut one = match which {
            0 => one,
            1 => one.in_shape_of(kind),
            _ => one.of_kind(kind),
        };
        if which == 3 {
            one.knows.clear();
        }
        let held = armed(g, 0, &mut one);
        let scene = Scene {
            sector: Sector::Field,
            flags: RoomFlags::default(),
            sky: 0,
            sun: 1,
            is_dark: false,
            people: vec![one],
            things: held.into_iter().collect(),
            kinds: Kinds::Some,
        };
        (scene, WHO[which], g.int(0..u64::MAX))
    };
    let mut server = rig();
    reaches(&WHO, 1000, blow, |(scene, which, seed)| {
        scene.enter(&mut server);
        server.tell(&format!("seed {seed}"));
        let theirs: i32 = server.ask("lands 0").parse().unwrap();
        assert_eq!(scene.ours_lands(seed), theirs, "{which}");
        cover(true, which);
    });
}

/// Whether somebody is safe from what another one can do to them, by how well that one can do it, by
/// their levels, and by what keeps it off: the same after the same draws.
#[test]
fn as_many_are_safe_as_in_the_server() {
    const BY: [Skill; 5] = [
        Skill::Summon,
        Skill::Charm,
        Skill::Bind,
        Skill::Circle,
        Skill::Backstab,
    ];
    let outcomes = [
        "nobody can do it",
        "no throw",
        "one saves them",
        "one does not",
        "of two",
        "of three",
        "none of two",
        "none of three",
    ];
    let two = |g: &mut Source| {
        let by = *g.pick(&BY);
        let who = user(g, by);
        let mut whom = Person {
            place: Place::Here,
            ..person(g, &[])
        };
        let mut some = || *g.pick(&[0, 0, Immunities::HOLD.0, Immunities::CHARM.0, u32::MAX]);
        whom.immunity = Immunity {
            immune: Immunities(some()),
            resistant: Immunities(some()),
            susceptible: Immunities(some()),
        };
        let scene = Scene {
            sector: Sector::Field,
            flags: RoomFlags::default(),
            sky: 0,
            sun: 1,
            is_dark: false,
            people: vec![who, whom],
            things: Vec::new(),
            kinds: Kinds::Some,
        };
        let against = *g.pick(&[Immunities(0), Immunities::HOLD, Immunities::CHARM]);
        // More than anything in the game gives. With 320 levels between them the odds of the server
        // would no longer fit into an `int`.
        let bonus = *g.weighted(&[(3, 0), (2, 7), (1, -4), (1, 60), (2, -60)]);
        (scene, by, bonus, against, g.int(0..u64::MAX))
    };
    let mut server = rig();
    reaches(
        &outcomes,
        4_000,
        two,
        |(scene, by, bonus, against, seed)| {
            scene.enter(&mut server);
            server.tell(&format!("seed {seed}"));
            let request = format!("saves 0 1 {} {bonus} {}", by.number(), against.0);
            let theirs = server.ask(&request);
            let (is_safe, drawn) = scene.ours_saves(by, bonus, against, seed);
            let ours = format!("{} {drawn}", i32::from(is_safe));
            assert_eq!(ours, theirs, "{by:?}, {bonus}, against {against:?}");
            let has = |kinds: Immunities| kinds.0 & against.0 != 0;
            let Immunity {
                immune,
                resistant,
                susceptible,
            } = scene.people[1].immunity;
            let throws = match (has(immune), has(resistant)) {
                (true, _) => 3,
                (false, true) => 2,
                (false, false) => 1,
            } - i32::from(has(susceptible));
            let outcome = match (is_safe, throws, drawn) {
                (true, _, 0) => "nobody can do it",
                (false, 0, 0) => "no throw",
                (true, 1, _) => "one saves them",
                (false, 1, _) => "one does not",
                (true, 2, _) => "of two",
                (false, 2, _) => "none of two",
                (true, 3, _) => "of three",
                (false, 3, _) => "none of three",
                other => panic!("{other:?}"),
            };
            cover(true, outcome);
        },
    );
}

/// What a shifter has made of their body costs mana each hour, and ends when there is none: with
/// nothing else, but for extra arms, which let go of all that they held. Hands are weapons by two
/// effects, and stay so for as long as there is mana for one.
#[test]
fn what_a_shifter_has_made_needs_mana() {
    const SKILLS: [Skill; 4] = [Skill::ChameleonSkin, Skill::Plate, Skill::Limb, Skill::Form];
    let outcomes = [
        "goes on",
        "is over",
        "one half is over",
        "falls into the inventory",
    ];
    let scenes = |g: &mut Source| {
        let skill = *g.pick(&SKILLS);
        let mut shifter = person(g, &[]);
        shifter.hit_points = 100;
        shifter.affected = AffectFlags::default();
        shifter.mana = *g.pick(&[0, 1, 2, 3, 4, 5, 6, 7, 100]);
        shifter.grown = grown(g, skill);
        if shifter.grown.len() > 1 && g.bool() {
            shifter.grown.remove(g.int(0..2));
        }
        let scene = Scene {
            sector: Sector::Field,
            flags: RoomFlags::default(),
            sky: 0,
            sun: 1,
            is_dark: false,
            people: vec![shifter],
            things: things(g),
            kinds: Kinds::Some,
        };
        (scene, skill)
    };
    let mut server = rig();
    reaches(&outcomes, 1_000, scenes, |(scene, skill)| {
        let theirs = scene.server_passes(&mut server, skill);
        assert_eq!(scene.ours_passes(skill), theirs);
        let (had, has) = (scene.people[0].grown.len(), &theirs.people[0].effects);
        let of_it = has
            .iter()
            .filter(|effect| effect[0] == i64::from(skill.number()));
        let left = of_it.count();
        cover(left == had, "goes on");
        cover(left == 0, "is over");
        cover(0 < left && left < had, "one half is over");
        let mut places = scene.things.iter().zip(&theirs.things);
        let falls = places.any(|(was, is)| matches!(was.at, At::Worn(..)) && is.at == [-1, 0]);
        assert!(!falls || skill == Skill::Limb && left == 0);
        cover(falls, "falls into the inventory");
    });
}

/// All that somebody can read of a feat.
fn texts_of(feat: &'static Feat) -> Vec<&'static str> {
    let mut texts = Vec::new();
    read_in(feat.before, &mut texts);
    if let Some(off) = feat.off {
        read_in(off.steps, &mut texts);
    }
    read_in(feat.begins, &mut texts);
    read_in(feat.well, &mut texts);
    read_in(feat.badly, &mut texts);
    for (_, other) in feat.instead {
        texts.append(&mut texts_of(other));
    }
    if let Whom::Held(nobody) = feat.whom {
        texts.push(nobody);
    }
    if let Some(choice) = feat.choice {
        texts.push(choice.names);
        texts.extend(choice.unknown);
        for (_, kind) in choice.kinds {
            texts.append(&mut texts_of(kind));
        }
    }
    texts
}

/// Each skill of the table goes the same way in both servers: who may use it, who reads what, what
/// is drawn, what it costs, and what the user and the others are and have then. Each text of each
/// skill is read, and each of these outcomes comes up. Some do for one or two skills only.
#[test]
fn skills_do_what_they_do_in_the_server() {
    const CASES: u64 = 800;
    let mut outcomes = BTreeMap::from(
        [
            "refused",
            "for somebody else",
            "nobody is meant",
            "gives something",
            "a flag by hand",
            "is over",
            "costs mana",
            "costs movement",
            "waits",
            "a god",
            "nothing drawn",
            "a monster does it",
            "a monster cannot do it",
            "a shape does what the own body could not",
            "a monster that knows nothing is changed",
            "hurts somebody",
            "misses",
            "is struck back",
            "dies of it",
            "a shield rocks them",
            "takes something off",
            "hands are something else",
        ]
        .map(|outcome| (outcome, 0)),
    );
    let mut differ = Vec::new();
    for typed in all_typed() {
        let command = typed.command;
        // What is wrong with one skill does not hide the next one.
        let same = catch_unwind(AssertUnwindSafe(|| {
            both_do_the_same(typed, CASES, &mut outcomes);
        }));
        if same.is_err() {
            differ.push(command);
        }
    }
    assert!(differ.is_empty(), "these are not the server's: {differ:?}");
    println!("{outcomes:#?}");
    let rare: Vec<_> = outcomes.iter().filter(|(_, times)| **times < 10).collect();
    assert!(rare.is_empty(), "{rare:?}");
}

fn both_do_the_same(typed: Typed, cases: u64, outcomes: &mut BTreeMap<&'static str, u64>) {
    let mut server = rig();
    let skill = typed.skill;
    let mut texts: BTreeMap<&str, u32> = typed.texts.iter().map(|text| (*text, 0)).collect();
    let mut done = 0;
    // Each of the things that can be chosen has texts of its own.
    let cases = cases * typed.choice.map_or(1, |choice| choice.kinds.len() as u64);
    let scenes = move |g: &mut Source| scene(g, &typed);
    reaches(&["refused"], cases, scenes, |(scene, line, seed)| {
        let (theirs, said) = scene.server_reads(&mut server, &line, seed);
        let came = what_came(&scene, skill, &theirs, &said);
        cover(came.contains(&"refused"), "refused");
        for outcome in came {
            *outcomes.get_mut(outcome).unwrap() += 1;
        }
        for text in &said {
            if let Some(times) = texts.get_mut(text.as_str()) {
                *times += 1;
            }
        }
        done += 1;
        scene.enter(&mut server);
        assert_eq!(scene.ours_reads(&line, seed), theirs, "{line}");
    });
    let rare: Vec<_> = texts.iter().filter(|(_, times)| **times < 3).collect();
    assert!(
        done < cases || rare.is_empty(),
        "hardly anybody read {rare:#?}"
    );
}

fn what_came(scene: &Scene, skill: Skill, seen: &Seen, said: &[String]) -> Vec<&'static str> {
    let refusals = [
        Refusal::Charmed,
        Refusal::Untrained,
        Refusal::Lost,
        Refusal::InPeace,
        Refusal::NoMana,
    ];
    let is_refused = refusals.iter().any(|refusal| {
        let (Line::Plain(text) | Line::Colored(text)) = refusal.text();
        said.iter().any(|said| said.as_bytes() == text)
    });
    let (before, after) = (&scene.people[0], &seen.people[0]);
    let of = i64::from(skill.number());
    let is_given = |who: usize| {
        let was = scene.people[who]
            .under
            .iter()
            .any(|(under, ..)| *under == skill);
        !was && seen.people[who]
            .effects
            .iter()
            .any(|effect| effect[0] == of)
    };
    let others = 1..seen.people.len();
    let by_hand = [AffectFlags::HIDE, AffectFlags::SNEAK, AffectFlags::BERSERK];
    let hurt = |is_so: &dyn Fn(i64, i64, i64) -> bool| {
        (seen.events.iter()).any(|event| {
            matches!(event, Event::Hurt { by, who, points, .. } if is_so(*by, *who, *points))
        })
    };
    let hurts = hurt(&|by, _, points| by == 0 && points > 0);
    let has_now = |flag: &AffectFlags| after.affected.has(*flag) && !before.affected.has(*flag);
    [
        ("refused", is_refused),
        ("for somebody else", others.clone().any(is_given)),
        (
            "nobody is meant",
            (seen.events.iter()).any(
                |event| matches!(event, Event::Reads { text, .. } if text.contains("Nobody here")),
            ),
        ),
        ("gives something", is_given(0)),
        (
            "a flag by hand",
            by_hand.iter().any(has_now) && !is_given(0),
        ),
        (
            "is over",
            said.iter()
                .any(|text| text.starts_with("You stop sneaking")),
        ),
        ("costs mana", after.mana < before.mana.into()),
        ("costs movement", after.moves < before.moves.into()),
        ("waits", after.waits > 0),
        ("a god", before.is_god && seen.drawn > 0),
        ("a monster does it", before.is_monster() && seen.drawn > 0),
        ("a monster cannot do it", before.is_monster() && is_refused),
        (
            "a shape does what the own body could not",
            before.is_shape()
                && !before.classes.levels.reach(&skill.terms().levels)
                && seen.drawn > 0,
        ),
        (
            "a monster that knows nothing is changed",
            before.is_untaught()
                && (before.under.iter())
                    .any(|(_, _, change)| is_changed_by(skill) == Some(change.on)),
        ),
        ("nothing drawn", seen.drawn == 0),
        ("hurts somebody", hurts),
        ("misses", hurt(&|by, _, points| by == 0 && points == 0)),
        ("is struck back", hurt(&|_, who, _| who == 0)),
        ("dies of it", before.hit_points > 0 && after.room.is_none()),
        (
            "a shield rocks them",
            hurt(&|by, who, _| by == 0 && scene.people[who as usize].shield == Shield::Rocks),
        ),
        (
            "takes something off",
            (scene.things.iter().zip(&seen.things))
                .any(|(was, is)| matches!(was.at, At::Worn(..)) && is.at == [-1, 0]),
        ),
        (
            "hands are something else",
            before.grown.is_empty() && after.effects.iter().any(|effect| effect[10] != 0),
        ),
    ]
    .into_iter()
    .filter_map(|(outcome, is_so)| is_so.then_some(outcome))
    .collect()
}
