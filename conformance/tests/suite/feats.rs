//! Skills that somebody uses: the line that they type, whether they may, the draw, what it costs
//! and all that comes of it, with the server's own functions beside `game::skills::feats`.

use std::collections::BTreeMap;

use conformance::drive::Program;
use conformance::spells::{
    At, BareHands, Body, COCOON, Event, Grown, KINDS, Kinds, POOL, Passes, Person, Place, Scene,
    Seen, Shield, Thing, against,
};
use conformance::world::{NOW, Seeded};
use conformance::{places::Lowest, properties::craft::CASES};
use ephyra::Source;
use game::class::{Class, Levels};
use game::effects::change::Change;
use game::effects::lasting::Hands;
use game::random::Random;
use game::skills::feats::{Feat, Whom, feat};
use game::skills::{Known, NOBODY, Refusal, Skill, Targets};
use game::telling::Line;
use game::world::code::Sector;
use game::world::flags::{
    AffectFlags, Immunities, MonsterFlags, MoreAffectFlags, PlayerFlags, RoomFlags,
};
use game::world::live::{Conditions, Slot, World};
use game::world::number::ItemNumber;
use game::world::template::Immunity;
use rules::position::Position;

use crate::seldom::{Brings, Seldom};
use crate::spells::{
    CHARMED, IMMUNITY, change, classes, in_a_field, person, rarely, read_in, rig, somebody,
};
use crate::{cover, reaches};

/// What somebody does in a fight in which others are.
const IN_A_BRAWL: [Skill; 18] = [
    Skill::Awe,
    Skill::Backstab,
    Skill::Bash,
    Skill::Bind,
    Skill::Circle,
    Skill::Contract,
    Skill::Disarm,
    Skill::Divert,
    Skill::Feint,
    Skill::Fury,
    Skill::Gouge,
    Skill::HeroicRescue,
    Skill::Kick,
    Skill::MonkKick,
    Skill::Rescue,
    Skill::ShieldPunch,
    Skill::Taunt,
    Skill::Trip,
];

/// `APPLY_DEX`
const DEXTERITY: i8 = 2;

/// `APPLY_CHAR_WEIGHT`
const WEIGHT: i8 = 10;

/// What somebody can also do to those who are too badly hurt to fight back.
const LEAVES_THEM_DOWN: [Skill; 4] = [Skill::Bind, Skill::Contract, Skill::Pinch, Skill::Stun];

/// All that are in the table, with their commands.
fn feats() -> Vec<(Skill, &'static Feat, &'static str)> {
    let commands = game::commands::Command::all().filter_map(|command| {
        Some((
            Skill::of(command)?,
            feat(Skill::of(command)?)?,
            command.name(),
        ))
    });
    commands.collect()
}

/// They know this skill, have the class and the level for it, the mana and the peace of mind, or
/// one of these is missing. Some are monsters, which have no class, and many of these know nothing.
/// Some are players in the shape of a monster.
pub(super) fn user(g: &mut Source, skill: Skill) -> Person {
    let mut user = Person {
        body: Body::Player,
        follows: None,
        flees: false,
        avenged: false,
        frail: false,
        gold: 0,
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
    // Some skills ask for more than their table price.
    let price = match skill {
        Skill::Taunt => 20,
        Skill::Blessing => i16::from(user.level()),
        _ => i16::try_from(terms.mana).unwrap(),
    };
    if skill == Skill::Explode && rarely(g, 3) {
        user.hit_points = g.int(1..=100);
    }
    // At level five a cry by the worst against the best always rounds down to nothing.
    if skill == Skill::WarCry && rarely(g, 6) {
        user.classes = Default::default();
        user.is_also(Class::Paladin, 5);
        user.alignment = -1000;
    }
    let steps = match skill {
        Skill::Circle => 15,
        Skill::Fury => 155,
        _ => 10,
    };
    user.mana = *g.weighted(&[(10, 200), (2, price), (2, price - 1)]);
    user.moves = *g.weighted(&[(6, 300), (1, steps), (1, steps - 1), (1, 0)]);
    // Whoever circles without that strikes like anybody else.
    if skill == Skill::Circle && !rarely(g, 4) {
        user.knows.push((Skill::Backstab, *g.pick(&[100, 60, 1])));
    }
    if [Skill::Bash, Skill::Trip].contains(&skill) && g.bool() {
        user.knows.push((Skill::Balance, *g.pick(&[95, 60, 1])));
    }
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
    ] {
        if rarely(g, one_in) {
            user.affected = user.affected.with(flag);
        }
    }
    // Somebody can be charmed and follow nobody: items 6723 and 6760 of the shipped world do that.
    if rarely(g, 40) {
        user.under.push(CHARMED);
    }
    if rarely(g, 6) {
        user.more = user.more.with(MoreAffectFlags::TOLERANCE);
    }
    if skill == Skill::Blessing && rarely(g, 6) {
        // The file kinds are not good enough. A monster can know it without a paladin level.
        user = user.into_monster();
        user.is_god = false;
    } else if rarely(g, 5) {
        let (kind, ..) = *g.pick(&KINDS);
        user = user.of_kind(kind);
        if rarely(g, 3) {
            user.knows.clear();
        }
    } else if rarely(g, 5) || takes_a_shape(skill) && g.bool() {
        let (kind, ..) = *g.pick(&KINDS);
        let kind = match takes_a_shape(skill) {
            true => *g.weighted(&[(2, kind), (1, POOL), (1, COCOON)]),
            false => kind,
        };
        user = user.in_shape_of(kind);
    }
    // The kind of a monster gives it a new alignment.
    if matches!(skill, Skill::LayHands | Skill::Blessing) && !rarely(g, 4) {
        user.alignment = *g.pick(&[350, 351, 1000]);
        if user.is_monster() {
            user.takes_up(Class::Paladin);
            // A made-up monster may have a negative maximum. Give both
            // games a living paladin even then, without changing that limit.
            user.hit_points = (user.most.hit_points / 2).max(1);
        }
    }
    if takes_a_shape(skill) {
        user.gold = *g.pick(&[0, 1, 250]);
    }
    user
}

/// With these a shifter gets another body.
fn takes_a_shape(skill: Skill) -> bool {
    matches!(skill, Skill::Melt | Skill::Cocoon | Skill::Shift)
}

/// What this skill makes of the body of a shifter, for as long as there is mana for it. The newest
/// is the last one.
pub(super) fn grown(g: &mut Source, skill: Skill) -> Vec<Grown> {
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
        Skill::ThoughtThrow => Some(75),
        Skill::Combustion => Some(76),
        Skill::Constrict => Some(77),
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
    // A weapon without sides breaks when it lands.
    let sides = if rarely(g, 8) { 0 } else { g.int(1..9) };
    held.values = [0, g.int(1..4), sides, g.int(0..14)];
    Some(held)
}

/// So many attackers of one that nobody can name that one any more: only whoever fights them already means
/// them still, by naming nobody.
const A_THRONG: usize = 6;

/// Who of these fights whom, who leads a group, and who is on a horse. The first one uses a skill for the
/// second one, more often than not. If there is a crowd, so many of the others attack the one it is about,
/// who fights one of them.
fn brawl(g: &mut Source, people: &mut [Person], skill: Skill, crowd: Option<(usize, usize)>) {
    // Whoever stabs from behind comes before a fight, more often than not.
    let is_unseen = skill == Skill::Backstab && !rarely(g, 4);
    // All attack one of the two, or everybody somebody.
    let all_on = *g.weighted(&[(4, None), (1, Some(0)), (1, Some(1))]);
    for who in 1..people.len() {
        let anybody = g.int(0..people.len());
        let some = match who {
            1 => *g.weighted(&[(2, 0), (1, people.len()), (3, anybody)]),
            _ => *g.weighted(&[(4, 1), (2, 0), (1, people.len()), (1, anybody)]),
        };
        let whom = match all_on.unwrap_or(some) {
            0 if is_unseen => 1,
            whom => whom,
        };
        people[who].fights = (whom != who && whom < people.len()).then_some(whom);
    }
    if let Some((whom, many)) = crowd {
        people[whom].fights = Some(2);
        for one in &mut people[2..2 + many] {
            one.fights = Some(whom);
        }
    }
    people[0].fights = match is_unseen || rarely(g, 3) {
        _ if crowd == Some((1, A_THRONG)) => Some(1),
        true => None,
        false => Some(g.int(1..people.len())),
    };
    for one in &mut *people {
        one.fights = one.fights.filter(|_| one.hit_points > 0);
    }
    // Whoever has stood up in a fight goes on with it.
    if rarely(g, 3) {
        people[0].falls = Some(Position::Standing);
    }
    if skill == Skill::HeroicRescue || skill == Skill::MonkKick && rarely(g, 4) {
        let group = AffectFlags::GROUP;
        for (who, one) in people.iter_mut().enumerate() {
            let is_with_them = who == 0 || rarely(g, 2);
            one.affected = match is_with_them && !rarely(g, 8) {
                true => one.affected.with(group),
                false => one.affected.without(group),
            };
            one.follows = (who > 0 && is_with_them).then_some(0);
        }
    }
    let here = |who: &usize| people[*who].place == Place::Here;
    let here: Vec<usize> = (1..people.len()).filter(here).collect();
    match here[..] {
        [_, mount, ..] if rarely(g, 8) => people[0].rides = Some(mount),
        [rider, mount, ..] if rarely(g, 7) => people[rider].rides = Some(mount),
        _ => {}
    }
    for one in &mut people[1..] {
        if one.body == Body::Monster && rarely(g, 8) {
            one.nature = one.nature.with(MonsterFlags::HUGE);
        }
    }
}

/// Some hold whom they fight. Nobody is held twice, or holds somebody and is held. It comes last, as nobody
/// holds one whom they do not fight.
fn grapple(g: &mut Source, people: &mut [Person], skill: Skill) {
    let mut is_bound = vec![false; people.len()];
    for who in 0..people.len() {
        let is_meant = who == 0 && skill == Skill::Contract && !rarely(g, 4);
        if let Some(whom) = people[who].fights
            && !is_bound[who]
            && !is_bound[whom]
            && (is_meant || rarely(g, 5))
        {
            (is_bound[who], is_bound[whom]) = (true, true);
            people[who].holds = true;
        }
    }
}

/// Near the successive gifts, including a party too big to count in full. An undead monster
/// may die of the first cure or of any of the three after it, and take the paladin along.
fn blessing(g: &mut Source, command: &str) -> (Scene, String, u64) {
    let mut paladin = person(g, &[]);
    paladin.classes = Default::default();
    paladin.is_also(Class::Paladin, *g.pick(&[30, 31, 39, 43, 51, 52, 55, 60]));
    paladin.is_also(Class::Warrior, 75);
    paladin.knows.push((Skill::Blessing, 100));
    paladin.alignment = 1_000;
    paladin.is_god = false;
    paladin.under.clear();
    paladin.affected = AffectFlags::GROUP;
    paladin.mana = 75;
    let mut other = person(g, &[]).into_monster();
    other.under.clear();
    other.is_god = false;
    other.affected = AffectFlags::default();
    other.alignment = *g.pick(&[0, 350, 351, 1_000]);
    other.race = conformance::spells::UNDEAD;
    other.hit_points = *g.pick(&[1, 300, 700, 1_100, 2_000]);
    other.avenged = g.bool();
    let mut people = vec![paladin, other];
    let many = *g.pick(&[0, 1, 2, 3, 5]);
    for _ in 0..many {
        let mut next = person(g, &people);
        next.affected = AffectFlags::GROUP;
        next.follows = Some(0);
        next.place = Place::Here;
        next.hit_points = 100;
        next.under.clear();
        next.is_god = false;
        people.push(next);
    }
    let scene = Scene {
        sector: Sector::Field,
        flags: RoomFlags::default(),
        rooms: Vec::new(),
        without: None,
        doors: Vec::new(),
        sky: 0,
        sun: 1,
        is_dark: false,
        snows: false,
        people,
        things: Vec::new(),
        kinds: Kinds::Some,
    };
    (scene, format!("{command} person1"), g.int(0..u64::MAX))
}

/// Whoever uses the skill, who else is there, and what they type.
pub(super) fn scene(
    g: &mut Source,
    skill: Skill,
    feat: &Feat,
    command: &str,
) -> (Scene, String, u64) {
    if skill == Skill::Blessing && rarely(g, 4) {
        return blessing(g, command);
    }
    let mut people = vec![user(g, skill)];
    let wins_over = matches!(skill, Skill::Hypnosis | Skill::Befriend);
    let is_a_brawl = IN_A_BRAWL.contains(&skill);
    // By chance alone, that many in the same room hardly ever attack the same one. Nobody can be bashed or
    // stabbed then, in a smaller crowd whoever is stabbed seldom turns around, and nobody hears what whoever is
    // attacked by many says.
    let crowd = match skill {
        Skill::Bash | Skill::Trip if rarely(g, 8) => Some((1, A_THRONG)),
        Skill::Divert if rarely(g, 8) => Some((0, A_THRONG)),
        Skill::Backstab | Skill::Circle if rarely(g, 8) => Some((1, 4)),
        Skill::Backstab | Skill::Circle if rarely(g, 4) => Some((1, 2)),
        Skill::Rescue | Skill::Taunt if g.bool() => Some((1, 1)),
        _ => None,
    };
    let others = match crowd {
        Some((_, many)) => 1 + many,
        None if is_a_brawl => *g.weighted(&[(1, 1), (2, 2), (3, 4), (3, 7)]),
        None => *g.weighted(&[(1, 0), (3, 1), (2, 3)]),
    };
    for _ in 0..others {
        let mut other = person(g, &people);
        // Some lie there with their wounds.
        let is_down = LEAVES_THEM_DOWN.contains(&skill) && rarely(g, 6);
        other.hit_points = match is_down {
            true => -g.int(0..4),
            false => other.hit_points.max(1),
        };
        if crowd.is_some() {
            other.place = Place::Here;
        }
        if rarely(g, 6) {
            other.affected = other.affected.with(AffectFlags::FLYING);
        }
        if rarely(g, 5) {
            other.position = Position::Sleeping;
        }
        // Hardly any player may attack another one.
        if skill.terms().targets.has(Targets::VIOLENT) && !rarely(g, 5) {
            other = other.into_monster();
            // The procedures of some give them a class, and with it other saving throws.
            if rarely(g, 3) {
                other.takes_up(*g.pick(&Class::ALL));
            } else if skill == Skill::Feint && g.bool() {
                // These have more than one blow in a turn.
                other = other.of_kind(g.pick(&KINDS).0);
            }
        }
        // Some have no eyes to gouge out any more, or have learned to fight without.
        if skill == Skill::Gouge {
            if rarely(g, 8) {
                other.affected = other.affected.with(AffectFlags::BLIND);
            }
            if g.bool() {
                other.knows = vec![(Skill::BlindFighting, *g.pick(&[100, 50]))];
            }
        }
        if skill == Skill::Befriend {
            other.race = *g.pick(&[0, 8, 9, 10, 11, 12, 13, 14, 15]);
            if rarely(g, 6) {
                other.under.push(CHARMED);
            }
            if other.body == Body::Monster && g.bool() {
                other.nature = other
                    .nature
                    .with(MonsterFlags::AGGRESSIVE)
                    .with(MonsterFlags::META_AGG);
            }
        }
        if wins_over {
            other.immunity = against(Immunities::CHARM, *g.weighted(&IMMUNITY));
        }
        if skill == Skill::WarCry && people[0].alignment == -1000 {
            other.alignment = 1000;
        }
        if skill == Skill::DrainMana && rarely(g, 3) {
            match g.bool() {
                true => other.immunity.resistant = Immunities::DRAIN,
                false => other.immunity.immune = Immunities::DRAIN,
            }
        }
        // No monster has power over a god.
        other.is_god &= other.body != Body::Monster;
        people.push(other);
    }
    for person in &mut people {
        person.shield = *g.weighted(&[(6, Shield::None), (1, Shield::Rocks), (1, Shield::Kills)]);
        person.frail = rarely(g, 6);
    }
    let held = people.iter_mut().enumerate();
    let things = held.filter_map(|(who, person)| armed(g, who, person));
    let mut things: Vec<Thing> = things.collect();
    // Few have by chance what they need to stab somebody.
    if [Skill::Backstab, Skill::Circle].contains(&skill) && !rarely(g, 4) {
        things.retain(|held| !matches!(held.at, At::Worn(0, Slot::Wielded)));
        let mut knife = Thing::new(At::Worn(0, Slot::Wielded), ItemNumber(3022));
        knife.values = [0, g.int(1..4), g.int(1..9), g.int(5..10)];
        things.push(knife);
    }
    for person in &mut people {
        if [Skill::Feint, Skill::Fury].contains(&skill) && rarely(g, 3) {
            person.blows = *g.pick(&[1, 3, 9, -2]);
        }
    }
    if skill == Skill::ShieldPunch {
        // The heavier whoever strikes is and what they hold in front of them, the harder it is.
        if !rarely(g, 8) {
            let shield = ItemNumber(*g.pick(&[3042, 3032]));
            things.push(Thing::new(At::Worn(0, Slot::Shield), shield));
        }
        for person in &mut people {
            let more = *g.weighted(&[(3, 0), (1, 120), (1, -120)]);
            person
                .under
                .push((Skill::Bless, 9, change(WEIGHT, more, 0)));
        }
        if people[0].body == Body::Player && g.bool() {
            people[0].chosen = PlayerFlags::SHOW_DAM;
        }
    }
    // Somebody has loaded a bow, which falls down together with what is loaded.
    if skill == Skill::Disarm {
        for who in 0..people.len() {
            if rarely(g, 3) {
                things.push(Thing::new(At::Worn(who, Slot::Loaded), ItemNumber(3022)));
            }
        }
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
        (Skill::Ego, change(DEXTERITY, -3, 0)),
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
    if people.len() > 1
        && people[1].follows.is_none()
        && (takes_a_shape(skill) && rarely(g, 3) || wins_over && rarely(g, 8))
    {
        people[0].follows = Some(1);
    }
    if is_a_brawl {
        brawl(g, &mut people, skill, crowd);
    } else if people.len() > 1 && rarely(g, 2) {
        people[0].fights = Some(g.int(1..people.len()));
        // Whoever has stood up in a fight goes on with it.
        if skill == Skill::Ego {
            people[0].falls = Some(Position::Standing);
        }
    } else if !here.is_empty() && rarely(g, 4) {
        people[0].rides = Some(*g.pick(&here));
    }
    // So much keeps somebody from a stab that by chance alone hardly any goes in. Half of them have what it
    // needs, and stab somebody who is here.
    let can_stab = [Skill::Backstab, Skill::Circle].contains(&skill) && g.bool();
    if can_stab {
        (people[0].mana, people[0].moves) = (200, 100);
        people[1].place = Place::Here;
        let is_circled = skill == Skill::Circle;
        people[0].fights = is_circled.then_some(1);
        for (who, one) in people.iter_mut().enumerate().skip(1) {
            // Nobody stabs whom they face, or while somebody attacks them.
            if one.fights == Some(0) && (who == 1 || !is_circled) {
                one.fights = None;
            }
        }
        things.retain(|thing| thing.at != At::Worn(0, Slot::Wielded));
        let mut dagger = Thing::new(At::Worn(0, Slot::Wielded), ItemNumber(3022));
        dagger.values = [0, g.int(1..4), g.int(1..9), g.int(5..10)];
        things.push(dagger);
    }
    if is_a_brawl {
        grapple(g, &mut people, skill);
    }
    let named = match g.weighted(&[(5, 0), (2, 1), (1, 2), (1, 3), (1, 4)]) {
        0 => format!("person{}", here.first().unwrap_or(&0)),
        1 => "self".to_owned(),
        2 => "2.person1".to_owned(),
        3 => "person2".to_owned(),
        _ => "nobody".to_owned(),
    };
    let name = match feat.whom {
        _ if crowd == Some((1, A_THRONG)) => String::new(),
        _ if can_stab => "person1".to_owned(),
        Whom::NamedButNotAll(_) if rarely(g, 6) => g
            .pick(&["all", " all", "ALL", "all person1", "allies"])
            .to_string(),
        Whom::Named | Whom::NamedButNotAll(_) | Whom::NamedAsFor(_) if !rarely(g, 5) => named,
        Whom::Seen(_) if rarely(g, 4) => format!("all {named}"),
        Whom::Seen(_) if rarely(g, 8) => format!("the {named}"),
        Whom::Seen(_) if rarely(g, 8) => format!("{named} now"),
        Whom::Seen(_) if rarely(g, 12) => "all".to_owned(),
        Whom::Seen(_) if !rarely(g, 12) => named,
        Whom::Oneself if rarely(g, 8) => named,
        // What can be made of hands, in all ways to write it, and what cannot.
        _ if feat.choice.is_some() => g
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
    let scene = in_the_room(g, people, things);
    (scene, format!("{command} {name}"), g.int(0..u64::MAX))
}

fn in_the_room(g: &mut Source, people: Vec<Person>, things: Vec<Thing>) -> Scene {
    Scene {
        sector: match rarely(g, 5) {
            true => Sector::Underwater,
            false => Sector::Field,
        },
        flags: match rarely(g, 5) {
            true => RoomFlags::INDOORS,
            false => RoomFlags::default(),
        },
        rooms: Vec::new(),
        without: None,
        doors: Vec::new(),
        sky: 0,
        sun: g.int(0..4),
        is_dark: rarely(g, 10),
        snows: rarely(g, 2),
        people,
        things,
        kinds: Kinds::Some,
    }
}

/// The check for a digit sees the first nine characters of the whole line after the command.
/// The amount comes from its start. Seven spends the last points they can give, for ten mana.
fn trade(g: &mut Source, command: &str) -> (Scene, String, u64) {
    let mut one = user(g, Skill::Cannibalize);
    let typed = *g.pick(&[
        "",
        "0",
        "the 7",
        "a5",
        "-1",
        "0 1",
        "000000007",
        "0000000007",
        "+7",
        "7more",
        "4294967303",
        "7",
        "8",
        "800000000",
    ]);
    one.hit_points = if typed == "800000000" {
        800_000_005
    } else {
        12
    };
    let most = game::recovery::amounts::most_mana(&one.classes, one.most.mana);
    one.mana = most.saturating_sub(*g.pick(&[9, 10, 10, 40]));
    let scene = in_the_room(g, vec![one], Vec::new());
    (scene, format!("{command} {typed}"), g.int(0..u64::MAX))
}

/// Three monsters of the same name. The last to arrive is farthest from the player.
fn ravens(skill: Skill) -> Scene {
    let mut psi = somebody();
    psi.is_also(Class::Psionicist, 60);
    psi.knows.push((skill, 100));
    let raven = |place| Person {
        place,
        file: Some(conformance::spells::PlayerFile {
            name: "raven",
            full: false,
        }),
        ..somebody().into_monster()
    };
    in_a_field(vec![
        psi,
        raven(Place::Here),
        raven(Place::Near),
        raven(Place::Far),
    ])
}

/// These skills take the whole argument and count in the world once, never first in this room.
fn far(g: &mut Source, skill: Skill, command: &str) -> (Scene, String, u64) {
    use conformance::spells::Elsewhere;

    let first = user(g, skill);
    let mut second = person(g, std::slice::from_ref(&first));
    second.place = *g.weighted(&[(1, Place::Here), (4, Place::Near), (3, Place::Far)]);
    second.fights = None;
    second.follows = None;
    let there = second.place;
    let mut scene = in_the_room(g, vec![first, second], Vec::new());
    let name = *g.weighted(&[
        (1, "me"),
        (1, "the person1"),
        (1, "person1 now"),
        (1, "person0"),
        (10, "person1"),
    ]);
    if rarely(g, 9) {
        scene.flags = scene.flags.with(RoomFlags::NO_TRAVEL_OUT);
    }
    if there != Place::Here && rarely(g, 4) {
        let flags = *g.pick(&[
            RoomFlags::NO_TRAVEL_IN,
            RoomFlags::BRUJAH_RM,
            RoomFlags::GOD_RM,
            RoomFlags::TUNNEL,
            RoomFlags::IMMORT_RM,
        ]);
        scene.rooms.push(Elsewhere {
            number: there.room(),
            sector: Sector::Inside,
            flags,
            most: 0,
        });
    }
    if rarely(g, 7) {
        scene.kinds = Kinds::None;
    }
    (scene, format!("{command} {name}"), g.int(0..u64::MAX))
}

/// Somebody has learned this, and mostly nothing keeps them from it.
pub(super) fn learned(g: &mut Source, skill: Skill, command: &str) -> (Scene, u64) {
    let melt = feat(Skill::Melt).expect("it is in the table");
    let (mut scene, _, seed) = scene(g, skill, melt, command);
    let me = &mut scene.people[0];
    if !rarely(g, 6) {
        (me.position, me.mana, me.fights) = (Position::Standing, 200, None);
        for flag in [
            AffectFlags::BLIND,
            AffectFlags::CHARM,
            AffectFlags::PARALYSIS,
        ] {
            me.affected = me.affected.without(flag);
        }
        scene.is_dark = false;
    }
    (scene, seed)
}

/// All goes the same way in both servers, and what comes of it.
pub(super) fn goes_alike(
    server: &mut Program,
    outcomes: &[&str],
    scenes: impl Fn(&mut Source) -> (Scene, String, u64) + Send + Sync + 'static,
    mut notes: impl FnMut(&Scene, &Seen, &dyn Fn(&str) -> bool),
) {
    reaches(outcomes, CASES, scenes, |(scene, line, seed)| {
        let (theirs, _) = scene.server_reads(server, &line, seed);
        assert_eq!(scene.ours_reads(&line, seed), theirs, "{line}");
        let reads = |what: &str| {
            let mut events = theirs.events.iter();
            events
                .any(|event| matches!(event, Event::Reads { who: 0, text } if text.contains(what)))
        };
        notes(&scene, &theirs, &reads);
    });
}

/// A monster that fights begins to know some skills, the better the higher its level is, and it
/// knows no more than 255 percent of one. Before patch 0223 it began at 0 again there: a monster of
/// level 62 knew 2 percent, where one of level 61 knew 254.
#[test]
fn a_fight_teaches_a_monster_its_moves() {
    use game::monsters::fighter::Move;
    let outcomes = ["armed", "more than there can be"];
    let fight = |g: &mut Source| {
        let mut fighter = person(g, &[]).into_monster();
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
            rooms: Vec::new(),
            without: None,
            doors: Vec::new(),
            sky: 0,
            sun: 1,
            is_dark: false,
            snows: false,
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
        for choice in Move::ALL {
            let which = choice.teaches();
            assert_eq!(world.skill_of(id, which), Some(0));
            let percent = choice.percent(level, is_armed);
            cover(percent > 255, "more than there can be");
            assert!(world.gets_skill(id, which, Known::percent(percent)));
            // Nobody is taught twice.
            assert!(world.gets_skill(id, which, Known::percent(1)));
        }
        let ours =
            Move::ALL.map(|choice| world.skill_of(id, choice.teaches()).unwrap().to_string());
        assert_eq!(ours.join(" "), theirs, "level {level}, armed: {is_armed}");
        cover(is_armed, "armed");
    });
}

/// Whoever is berserk hits harder if they have a list of what they can do: a player, also in the shape
/// of a monster, a monster that learned a skill in a fight, and even one
/// that forgot it again. A monster never taught one and without a
/// class does not, whatever makes it berserk.
#[test]
fn whoever_has_learned_something_rages() {
    const WHO: [&str; 5] = [
        "a player",
        "a player in a shape",
        "a monster that went berserk in a fight",
        "a monster that knows nothing",
        "a monster that forgot its last skill",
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
        } else if which == 4 {
            // As for the eye tyrant in spec_mobs.c.
            one.knows = vec![(Skill::Blast, 101), (Skill::Blast, 0)];
        }
        let held = armed(g, 0, &mut one);
        let scene = Scene {
            sector: Sector::Field,
            flags: RoomFlags::default(),
            rooms: Vec::new(),
            without: None,
            doors: Vec::new(),
            snows: false,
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

/// The first one can do this, and the second one is more or less safe from it.
fn who_and_whom(g: &mut Source, by: Skill) -> Scene {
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
    Scene {
        sector: Sector::Field,
        flags: RoomFlags::default(),
        rooms: Vec::new(),
        without: None,
        doors: Vec::new(),
        sky: 0,
        sun: 1,
        is_dark: false,
        snows: false,
        people: vec![who, whom],
        things: Vec::new(),
        kinds: Kinds::Some,
    }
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
        let scene = who_and_whom(g, by);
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

/// Luck decides about two effects when their time is over: whether a charm that would end holds for
/// another hour, and whether somebody comes round from a stun before its time, and fights on.
#[test]
fn luck_lets_go() {
    const CHARMS: [Skill; 3] = [Skill::Charm, Skill::Hypnosis, Skill::PhantasmalKiller];
    let outcomes = [
        "a charm goes on",
        "a charm holds",
        "a charm breaks",
        "a stun goes on",
        "a stun is over",
        "and they fight on",
        "with somebody else",
        "a charm of somebody who is gone",
        "a stun of somebody who is gone",
        "a charm of a monster",
    ];
    let scenes = |g: &mut Source| {
        let is_a_stun = g.bool();
        let of = if is_a_stun {
            Skill::Bash
        } else {
            *g.pick(&CHARMS)
        };
        let mut scene = who_and_whom(g, of);
        let [who, whom] = &mut scene.people[..] else {
            unreachable!()
        };
        // What somebody throws off as they begin to fight is compared with the fight.
        (who.affected, whom.affected) = Default::default();
        if rarely(g, 5) {
            *who = Person {
                knows: Vec::new(),
                ..who.clone().into_monster()
            };
        }
        let left = *g.pick(&[0, 1, 1, 2, 5]);
        let flag = if is_a_stun {
            whom.position = Position::Stunned;
            let another = Person {
                place: Place::Here,
                affected: AffectFlags::default(),
                follows: None,
                rides: None,
                ..person(g, &[])
            };
            let [by, others] = *g.pick(&[[false, false], [true, false], [false, true]]);
            who.fights = by.then_some(1);
            scene.people.push(Person {
                fights: others.then_some(1),
                ..another
            });
            AffectFlags::PARALYSIS
        } else {
            whom.follows = Some(0);
            AffectFlags::CHARM
        };
        scene.people[1].under = vec![(of, left, change(0, 0, flag.0))];
        let over = Passes {
            who: 1,
            of,
            by: (!rarely(g, 6)).then_some(0),
            bonus: if is_a_stun {
                g.int(-6..=6)
            } else {
                g.int(0..30)
            },
            is_a_stun,
        };
        (scene, over, g.int(0..u64::MAX))
    };
    let mut server = rig();
    reaches(&outcomes, 2_000, scenes, |(scene, over, seed)| {
        let theirs = scene.server_passes(&mut server, &over, seed);
        assert_eq!(scene.ours_passes(&over, seed), theirs, "{over:?}");
        let left = i64::from(scene.people[1].under[0].1);
        let is_over = theirs.people[1].effects.is_empty();
        if over.is_a_stun {
            cover(!is_over, "a stun goes on");
            cover(is_over, "a stun is over");
            let fights = |who: usize| is_over && scene.people[who].fights.is_some();
            cover(fights(0), "and they fight on");
            cover(fights(2), "with somebody else");
            cover(over.by.is_none(), "a stun of somebody who is gone");
        } else {
            cover(left > 1, "a charm goes on");
            cover(left <= 1 && !is_over, "a charm holds");
            cover(is_over, "a charm breaks");
            cover(over.by.is_none(), "a charm of somebody who is gone");
            cover(scene.people[0].is_monster(), "a charm of a monster");
        }
    });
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
            rooms: Vec::new(),
            without: None,
            doors: Vec::new(),
            sky: 0,
            sun: 1,
            is_dark: false,
            snows: false,
            people: vec![shifter],
            things: things(g),
            kinds: Kinds::Some,
        };
        (scene, skill)
    };
    let mut server = rig();
    reaches(&outcomes, 1_000, scenes, |(scene, skill)| {
        let over = Passes {
            who: 0,
            of: skill,
            by: None,
            bonus: 0,
            is_a_stun: false,
        };
        let theirs = scene.server_passes(&mut server, &over, 0);
        assert_eq!(scene.ours_passes(&over, 0), theirs);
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

/// A draw from one of the two generators. The second draw is decisive
/// only after a first one that defeats every save.
enum Roll {
    Number(u8),
    Percent,
    Second,
}

/// Something that one draw decides between two people.
struct Odds {
    /// What counts for it here.
    when: &'static str,
    skill: Skill,
    /// How the three stand: whoever does it, whom they mean, and another one.
    stand: fn(&mut Scene),
    draw: Roll,
    /// What comes of it for the draws on one side.
    then: &'static str,
}

const ODDS: [Odds; 19] = [
    Odds {
        when: "somebody resists the bard",
        skill: Skill::Suggestion,
        stand: |scene| {
            let lute = Thing::new(At::Worn(0, Slot::Held), crate::suggesting::LUTE);
            scene.things.push(lute);
            resists(scene, Immunities::BARD);
        },
        draw: Roll::Percent,
        then: "does what the bard suggests",
    },
    Odds {
        when: "somebody sees the thief",
        skill: Skill::Backstab,
        stand: |_| {},
        draw: Roll::Number(100),
        then: "the stab goes in",
    },
    Odds {
        when: "somebody does not see the thief",
        skill: Skill::Backstab,
        stand: |scene| scene.people[0].affected = AffectFlags::INVISIBLE,
        draw: Roll::Number(100),
        then: "the stab goes in",
    },
    Odds {
        when: "somebody sees the thief, and fights another one",
        skill: Skill::Backstab,
        stand: |scene| scene.people[1].fights = Some(2),
        draw: Roll::Number(100),
        then: "the stab goes in",
    },
    Odds {
        when: "a thief gets around somebody",
        skill: Skill::Circle,
        stand: |scene| scene.people[0].fights = Some(1),
        draw: Roll::Number(100),
        then: "nobody is struck",
    },
    Odds {
        when: "a thief gets around somebody whom two attack",
        skill: Skill::Circle,
        stand: |scene| {
            scene.people[0].fights = Some(1);
            scene.people[2].fights = Some(1);
        },
        draw: Roll::Number(100),
        then: "nobody is struck",
    },
    Odds {
        when: "a thief is behind somebody in a fight",
        skill: Skill::Circle,
        stand: |scene| scene.people[0].fights = Some(1),
        draw: Roll::Second,
        then: "the stab goes in",
    },
    Odds {
        when: "somebody gets out of a grip",
        skill: Skill::Bind,
        stand: |_| {},
        draw: Roll::Number(100),
        then: "holds somebody from now on",
    },
    Odds {
        when: "cold does not harm the eyes",
        skill: Skill::Gouge,
        stand: |scene| resists(scene, Immunities::COLD),
        draw: Roll::Percent,
        then: "is blind",
    },
    Odds {
        when: "energy does not harm the eyes",
        skill: Skill::Gouge,
        stand: |scene| resists(scene, Immunities::ENERGY),
        draw: Roll::Percent,
        then: "is blind",
    },
    Odds {
        when: "a shield is something blunt",
        skill: Skill::ShieldPunch,
        stand: |scene| {
            let shield = Thing::new(At::Worn(0, Slot::Shield), ItemNumber(3042));
            scene.things.push(shield);
            resists(scene, Immunities::BLUNT);
        },
        draw: Roll::Percent,
        then: "hurts somebody",
    },
    Odds {
        when: "awe is energy",
        skill: Skill::Awe,
        stand: |scene| {
            scene.people[0].fights = Some(1);
            scene.people[1].fights = Some(0);
            resists(scene, Immunities::ENERGY);
        },
        draw: Roll::Percent,
        then: "fights nobody any more",
    },
    Odds {
        when: "an enemy falls for it",
        skill: Skill::Divert,
        stand: |scene| {
            scene.people[0].fights = Some(2);
            scene.people[2].fights = Some(0);
        },
        draw: Roll::Percent,
        then: "the two fight each other",
    },
    Odds {
        when: "a kick meets resistance",
        skill: Skill::Kick,
        stand: |scene| resists(scene, Immunities::BLUNT),
        draw: Roll::Percent,
        then: "hurts somebody",
    },
    Odds {
        when: "the weapon leaves their hands",
        skill: Skill::Disarm,
        stand: |scene| {
            for who in 0..=1 {
                let knife = Thing::new(At::Worn(who, Slot::Wielded), ItemNumber(3022));
                scene.things.push(knife);
            }
        },
        draw: Roll::Number(101),
        then: "a weapon falls down",
    },
    Odds {
        when: "a bash gets past the save",
        skill: Skill::Bash,
        stand: fails_the_save,
        draw: Roll::Percent,
        then: "throws somebody down",
    },
    Odds {
        when: "a trip gets past the save",
        skill: Skill::Trip,
        stand: fails_the_save,
        draw: Roll::Percent,
        then: "throws somebody down",
    },
    Odds {
        when: "a pinch leaves them stunned",
        skill: Skill::Pinch,
        stand: |_| {},
        draw: Roll::Number(20),
        then: "is stunned",
    },
    Odds {
        when: "they try to save against a stun",
        skill: Skill::Stun,
        stand: |_| {},
        draw: Roll::Number(20),
        then: "is stunned",
    },
];

fn resists(scene: &mut Scene, kinds: Immunities) {
    scene.people[1].immunity.resistant = kinds;
}

/// Bash and trip first check a save. Even twenty cannot beat it here.
/// The percent that follows uses the other generator.
fn fails_the_save(scene: &mut Scene) {
    scene.people[1].saving_throws = [40; 5];
}

/// A seed for each possible outcome of the deciding draw.
fn seeds_for_each(draw: Roll) -> BTreeMap<i32, u64> {
    let count = match draw {
        Roll::Number(sides) => usize::from(sides),
        Roll::Percent | Roll::Second => 100,
    };
    let mut seeds = BTreeMap::new();
    for seed in 0..1_000_000 {
        let mut random = Seeded::new(seed);
        let number = match draw {
            Roll::Number(sides) => random.number(1, sides.into()),
            Roll::Percent => random.percent(),
            Roll::Second if random.number(1, 100) > 95 => random.number(1, 100),
            Roll::Second => continue,
        };
        seeds.entry(number).or_insert(seed);
        if seeds.len() == count {
            return seeds;
        }
    }
    panic!("only {} numbers come up", seeds.len());
}

/// Compare every possible deciding draw and require exactly one change of outcome.
#[test]
fn a_contest_turns_on_the_same_number_as_in_the_server() {
    let mut server = rig();
    for odds in ODDS {
        let skill = odds.skill;
        let command = game::commands::Command::all()
            .find(|command| Skill::of(*command) == Some(skill))
            .expect("it is in the table");
        let rest = if skill == Skill::Suggestion {
            " say hello"
        } else {
            ""
        };
        let line = format!("{} person1{rest}", command.name());
        let mut user = Person {
            knows: vec![(skill, 60), (Skill::Backstab, 60)],
            ..somebody()
        };
        // The two are of one level.
        let least = |class: &Class| skill.terms().levels.of(*class);
        let class = { Class::ALL.into_iter() }.min_by_key(least);
        let class = class.expect("there are some");
        let level = least(&class).max(50);
        user.is_also(class, level);
        let mut other = somebody();
        other.is_also(Class::Warrior, level);
        let other = other.into_monster();
        let mut scene = in_a_field(vec![user, other.clone(), other]);
        if [Skill::Backstab, Skill::Circle].contains(&skill) {
            let mut knife = Thing::new(At::Worn(0, Slot::Wielded), ItemNumber(3022));
            knife.values = [0, 1, 4, 5];
            scene.things.push(knife);
        }
        (odds.stand)(&mut scene);

        let seeds = seeds_for_each(odds.draw);
        let came = seeds.values().map(|seed| {
            let (theirs, said) = scene.server_reads(&mut server, &line, *seed);
            assert_eq!(scene.ours_reads(&line, *seed), theirs, "{}", odds.when);
            what_came(&scene, skill, &theirs, &said).contains(&odds.then)
        });
        let came: Vec<bool> = came.collect();
        let turns = came.windows(2).filter(|two| two[0] != two[1]).count();
        assert_eq!(turns, 1, "{}: {came:?}", odds.when);
    }
}

/// All that somebody can read of a feat.
fn texts_of(feat: &'static Feat) -> Vec<&'static str> {
    let mut texts = Vec::new();
    if let Whom::NamedButNotAll(text) = feat.whom {
        texts.push(text);
    }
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
/// skill is read, and each of these outcomes comes up.
#[test]
fn skills_do_what_they_do_in_the_server() {
    let outcomes = [
        Brings::These(
            &[Skill::Scry],
            &[
                "a distant vision",
                "the target is immortal",
                "the window stays closed",
                "the target cannot be found",
            ],
        ),
        Brings::These(
            &[Skill::GreaterGate, Skill::LesserGate],
            &[
                "a pair opens",
                "the traveller is here",
                "blocked before drawing",
                "the gate was not found",
                "no concentration",
            ],
        ),
        Brings::These(
            &[Skill::Cannibalize],
            &[
                "a trade leaves five",
                "the energy is lost",
                "refuses too much energy",
                "cannot spend the fifth",
                "spends zero",
                "needs a number",
                "refuses a negative amount",
            ],
        ),
        Brings::Each(&[
            "refused",
            "nothing drawn",
            "waits",
            "a god",
            "a monster does it",
            "a monster cannot do it",
            "a shape does what the own body could not",
        ]),
        Brings::These(
            &[
                Skill::Adrenalize,
                Skill::Backstab,
                Skill::Bash,
                Skill::Circle,
                Skill::Disarm,
                Skill::Divert,
                Skill::Kick,
                Skill::Levitate,
                Skill::MonkKick,
                Skill::Rescue,
                Skill::Taunt,
                Skill::Trip,
                Skill::Thrust,
                Skill::Blast,
                Skill::Combustion,
                Skill::Constrict,
                Skill::Befriend,
                Skill::Hypnosis,
                Skill::ThoughtThrow,
                Skill::Awe,
                Skill::Bind,
                Skill::Ego,
                Skill::Gouge,
                Skill::Pinch,
                Skill::Stun,
                Skill::Feint,
                Skill::Fury,
                Skill::ShieldPunch,
                Skill::DrainMana,
                Skill::Blessing,
                Skill::LayHands,
                Skill::WarCry,
            ],
            &["nobody is meant"],
        ),
        Brings::These(
            &[Skill::Adrenalize, Skill::Levitate, Skill::Ego],
            &["for somebody else"],
        ),
        Brings::These(
            &[
                Skill::Adrenalize,
                Skill::ChameleonSkin,
                Skill::Form,
                Skill::Gills,
                Skill::GreatSight,
                Skill::IllusionaryShroud,
                Skill::Levitate,
                Skill::Limb,
                Skill::Meditate,
                Skill::Plate,
                Skill::SpellShield,
                Skill::Tolerance,
                Skill::Vanish,
                Skill::Wings,
            ],
            &["gives something"],
        ),
        Brings::These(
            &[
                Skill::Adrenalize,
                Skill::Blast,
                Skill::ChameleonSkin,
                Skill::Combustion,
                Skill::Constrict,
                Skill::Form,
                Skill::Gills,
                Skill::GreatSight,
                Skill::Befriend,
                Skill::Hypnosis,
                Skill::IllusionaryShroud,
                Skill::Levitate,
                Skill::Limb,
                Skill::MonkKick,
                Skill::Plate,
                Skill::SpellShield,
                Skill::Taunt,
                Skill::ThoughtThrow,
                Skill::Tolerance,
                Skill::Vanish,
                Skill::Wings,
                Skill::Awe,
                Skill::Bind,
                Skill::Brainstorm,
                Skill::Contract,
                Skill::Ego,
                Skill::Explode,
                Skill::Blessing,
                Skill::LayHands,
                Skill::PhantasmalKiller,
                Skill::WarCry,
            ],
            &["costs mana"],
        ),
        Brings::These(
            &[Skill::Hide, Skill::Sneak, Skill::Berserk],
            &["a flag by hand"],
        ),
        Brings::These(&[Skill::Sneak], &["is over"]),
        Brings::These(
            &[
                Skill::Backstab,
                Skill::Bash,
                Skill::Berserk,
                Skill::Circle,
                Skill::Disarm,
                Skill::Divert,
                Skill::HeroicRescue,
                Skill::Kick,
                Skill::Rescue,
                Skill::Thrust,
                Skill::Trip,
                Skill::Explode,
                Skill::Feint,
                Skill::Flail,
                Skill::Fury,
                Skill::Gouge,
                Skill::Pinch,
                Skill::ShieldPunch,
                Skill::Stun,
            ],
            &["costs movement"],
        ),
        Brings::These(
            &[
                Skill::Hide,
                Skill::Sneak,
                Skill::Thrust,
                Skill::Blast,
                Skill::Combustion,
                Skill::Constrict,
                Skill::ThoughtThrow,
            ],
            &["a monster that knows nothing is changed"],
        ),
        Brings::These(
            &[
                Skill::Thrust,
                Skill::Blast,
                Skill::Combustion,
                Skill::Constrict,
                Skill::Kick,
                Skill::MonkKick,
                Skill::ThoughtThrow,
                Skill::Brainstorm,
                Skill::Contract,
                Skill::Explode,
                Skill::Flail,
                Skill::WarCry,
            ],
            &["misses"],
        ),
        Brings::These(
            &[
                Skill::Thrust,
                Skill::Blast,
                Skill::Combustion,
                Skill::Constrict,
                Skill::Kick,
                Skill::MonkKick,
                Skill::ThoughtThrow,
                Skill::Contract,
                Skill::ShieldPunch,
            ],
            &["hurts somebody", "a shield rocks them"],
        ),
        Brings::These(&[Skill::ShieldPunch], &["reads how much it hurts"]),
        Brings::These(
            &[Skill::Feint],
            &[
                "the other one has more blows",
                "the other one has fewer blows",
            ],
        ),
        Brings::These(&[Skill::Fury], &["has more blows"]),
        Brings::These(
            &[Skill::Disarm, Skill::Feint, Skill::Fury],
            &["a monster turns on them"],
        ),
        Brings::These(
            &[Skill::ThoughtThrow, Skill::Bash, Skill::Trip],
            &["throws somebody down"],
        ),
        Brings::These(
            &[Skill::Bash, Skill::Trip],
            &["keeps their balance", "runs from the blow"],
        ),
        Brings::These(
            &[Skill::Bash, Skill::Trip, Skill::Disarm, Skill::Bind],
            &["falls down themselves"],
        ),
        Brings::These(&[Skill::Kick], &["misses them and fights them"]),
        Brings::These(
            &[Skill::MonkKick],
            &["a monk names nobody they may kick", "a monk falls down"],
        ),
        Brings::These(
            &[Skill::Disarm],
            &[
                "a weapon falls down",
                "what was loaded falls with it",
                "there is no weapon",
            ],
        ),
        Brings::These(
            &[Skill::Brainstorm, Skill::Explode, Skill::Flail],
            &["hurts two at least", "nobody is there to be hurt"],
        ),
        Brings::These(&[Skill::Brainstorm], &["hurts one half as much"]),
        Brings::These(
            &[Skill::Explode],
            &["is hurt as well", "dies of their own shards"],
        ),
        Brings::These(&[Skill::Thrust], &["a weapon breaks"]),
        Brings::These(
            &[Skill::Thrust, Skill::Pinch, Skill::Stun],
            &["is struck back"],
        ),
        Brings::These(
            &[
                Skill::Thrust,
                Skill::Blast,
                Skill::Pinch,
                Skill::Stun,
                Skill::Brainstorm,
                Skill::Explode,
                Skill::Flail,
                Skill::WarCry,
            ],
            &["dies of it"],
        ),
        Brings::These(
            &[Skill::Backstab, Skill::Circle],
            &[
                "the stab goes in",
                "it is a blow like any other",
                "whoever was stabbed turns on them",
                "whoever was stabbed goes on with another fight",
                "whoever was stabbed dies of it",
                "whoever stabs dies of it",
            ],
        ),
        Brings::These(
            &[Skill::Backstab, Skill::Circle],
            &["whoever was stabbed is held"],
        ),
        Brings::These(&[Skill::Circle], &["nobody is struck"]),
        Brings::These(
            &[Skill::Awe],
            &[
                "fights nobody any more",
                "is told to fight, and does already",
            ],
        ),
        Brings::These(
            &[Skill::Bind],
            &[
                "holds somebody from now on",
                "holds one who cannot fight back",
                "whoever is held has held another one",
            ],
        ),
        Brings::These(&[Skill::Gouge], &["is blind"]),
        Brings::These(
            &[Skill::Bash, Skill::Pinch, Skill::Trip, Skill::Stun],
            &["is stunned"],
        ),
        Brings::These(
            &[Skill::Pinch, Skill::Stun],
            &["whoever lies there does not strike back"],
        ),
        Brings::These(
            &[Skill::Rescue, Skill::Taunt],
            &["the enemy turns on whoever helps"],
        ),
        Brings::These(
            &[Skill::HeroicRescue],
            &[
                "two at least turn on whoever helps",
                "to help makes them better",
                "to help makes them worse",
            ],
        ),
        Brings::These(
            &[Skill::Divert],
            &[
                "the two fight each other",
                "one of the two goes on with another fight",
            ],
        ),
        Brings::These(
            &[Skill::Form, Skill::Limb, Skill::Plate],
            &["takes something off"],
        ),
        Brings::These(&[Skill::Form], &["hands are something else"]),
        Brings::These(
            &[Skill::Befriend],
            &["a friend without upkeep", "an animal attacks"],
        ),
        Brings::These(
            &[Skill::Hypnosis],
            &[
                "obeys from now on",
                "turns on whoever tried it",
                "resists such charms from now on",
                "is immune against such charms from now on",
            ],
        ),
        Brings::These(
            &[Skill::Cocoon, Skill::Melt],
            &[
                "a new shape",
                "out of another shape",
                "their fight ends",
                "nobody follows them",
                "they follow no longer",
                "what is upon them comes along",
            ],
        ),
        Brings::These(&[Skill::Melt], &["their things fall", "their coins fall"]),
        Brings::These(
            &[Skill::DrainMana],
            &["gets mana", "somebody resists, and loses some of it"],
        ),
        Brings::These(
            &[Skill::LayHands],
            &["heals somebody", "heals somebody good", "heals all wounds"],
        ),
        Brings::These(
            &[Skill::Blessing],
            &[
                "a blessing costs half",
                "the blessing costs a life",
                "the blessing costs both lives",
                "the last gift",
                "no gift or wait",
            ],
        ),
        Brings::These(
            &[Skill::PhantasmalKiller],
            &[
                "a phantasm follows them",
                "a missing phantasm costs mana but no wait",
            ],
        ),
        Brings::These(&[Skill::WarCry], &["paralyses somebody"]),
    ];
    let feats = feats();
    let texts = { feats.iter() }.flat_map(|(skill, feat, _)| {
        let texts = texts_of(feat).into_iter();
        texts.map(move |text| (*skill, text))
    });
    let mut offered: Vec<_> = feats
        .iter()
        .map(|&(skill, feat, name)| (skill, Some(feat), name))
        .collect();
    offered.push((Skill::Cannibalize, None, "canibalize"));
    offered.push((Skill::GreaterGate, None, "ggate"));
    offered.push((Skill::LesserGate, None, "lgate"));
    offered.push((Skill::Scry, None, "scry"));
    let all: Vec<Skill> = offered.iter().map(|(skill, ..)| *skill).collect();
    let cases = |of: Vec<Skill>| {
        let of = offered.iter().filter(|(skill, ..)| of.contains(skill));
        let of: Vec<_> = of.copied().collect();
        move |g: &mut Source| {
            let (skill, feat, command) = *g.pick(&of);
            let case = match feat {
                Some(feat) => scene(g, skill, feat, command),
                None if skill == Skill::Cannibalize => trade(g, command),
                None => far(g, skill, command),
            };
            (skill, case)
        }
    };
    let mut server = rig();
    let scene = ravens(Skill::LesserGate);
    server.tell("miss_second_gate");
    let (seen, _) = scene.server_reads(&mut server, "lgate raven", 4);
    assert!(seen.read_by(0).contains("Gateways are currently"));
    assert_eq!((seen.people[0].mana, seen.people[0].waits), (100, 0));
    assert!(seen.built.is_empty());
    for (line, to) in [("lgate raven", Place::Far), ("lgate 2.raven", Place::Near)] {
        let (seen, _) = scene.server_reads(&mut server, line, 4);
        assert_eq!(seen.built.len(), 2);
        assert_eq!(seen.people.last().unwrap().room, Some(to.room().0));
        assert_eq!(scene.ours_reads(line, 4), seen);
    }

    let mut scene = ravens(Skill::Scry);
    scene.flags = RoomFlags::NO_TRAVEL_OUT;
    for (line, to) in [("scry raven", Place::Far), ("scry 2.raven", Place::Near)] {
        let (seen, _) = scene.server_reads(&mut server, line, 4);
        assert!(seen.events.contains(&Event::Scries {
            who: 0,
            room: to.room().0,
        }));
        assert_eq!(seen.people[0].room, Some(Place::Here.room().0));
        assert_eq!(scene.ours_reads(line, 4), seen);
    }

    // Entry caps hit points. Give the skill the full count directly here.
    let mut psionicist = somebody();
    psionicist.is_also(Class::Psionicist, 60);
    psionicist.knows.push((Skill::Cannibalize, 100));
    psionicist.hit_points = 800_000_005;
    let scene = in_a_field(vec![psionicist]);
    let line = "canibalize 800000000";
    let (seen, _) = scene.server_reads(&mut server, line, 0);
    let read = seen.read_by(0);
    assert!(read.contains("Your mind cannot handle that much"), "{read}");
    assert_eq!(seen.people[0].hit_points, 800_000_005);
    assert_eq!(scene.ours_reads(line, 0), seen);

    let mut seldom = Seldom::new(texts, &outcomes);
    hypnosis_at_the_limits(&mut server, &mut seldom);
    friends_at_the_limit(&mut server, &mut seldom);
    blessings_at_the_limits(&mut server, &mut seldom);
    phantasms_at_the_limit(&mut server, &mut seldom);
    drain_against_immunity(&mut server);
    seldom.compare("skills", &all, cases, |seldom, (skill, case)| {
        let (scene, line, seed) = case;
        let (theirs, said) = scene.server_reads(&mut server, &line, seed);
        seldom.notes(skill, &said, what_came(&scene, skill, &theirs, &said));
        assert_eq!(scene.ours_reads(&line, seed), theirs, "{line}");
    });
}

/// The paladin level sets the gifts. The highest level sets the price and how
/// many saving throws are blessed. On a fatal cure the cost is visible at impact.
fn blessings_at_the_limits(server: &mut Program, seldom: &mut Seldom) {
    let skill = Skill::Blessing;
    let mut paladin = somebody();
    paladin.is_also(Class::Paladin, 52);
    paladin.is_also(Class::Warrior, 75);
    paladin.knows.push((skill, 100));
    paladin.alignment = 1_000;
    paladin.mana = 91;
    let seed = |roll| {
        (0..10_000)
            .find(|&n| Seeded::new(n).number(1, 101) == roll)
            .unwrap()
    };
    let (good, bad) = (seed(100), seed(101));
    let line = "bless person1";
    // The full level times alignment is 2 to the 32nd power. Both blessings
    // should include the last gift. Neither character is undead.
    let mut giver = somebody();
    giver.is_also(Class::Paladin, 64);
    giver.knows.push((Skill::Blessing, 100));
    giver.alignment = 67_108_864;
    let scene = in_a_field(vec![giver, somebody()]);
    let (given, _) = scene.server_reads(server, line, good);
    let potion = conformance::spells::Cast {
        spell: Skill::Blessing,
        level: 64,
        source: game::spells::working::Source::Potion,
        on: Some(conformance::spells::On::Person(0)),
        seed: good,
    };
    let (drunk, _) = scene.server(server, &potion);
    let holy = "An awesome feeling of holy power";
    assert_eq!(
        (
            given.read_by(1).contains(holy),
            drunk.read_by(0).contains(holy)
        ),
        (true, true)
    );
    assert_eq!(scene.ours_reads(line, good), given);
    assert_eq!(scene.ours(&potion), drunk);

    let mut give = |people, roll| {
        let scene = in_a_field(people);
        let (seen, said) = scene.server_reads(server, line, roll);
        assert_eq!(scene.ours_reads(line, roll), seen);
        seldom.notes(skill, &said, what_came(&scene, skill, &seen, &said));
        seen
    };
    let cost = |seen: &Seen| (seen.people[0].mana, seen.people[0].waits);
    let mut short = paladin.clone();
    short.mana = 74;
    let refusal = give(vec![short, somebody()], good);
    assert_eq!(cost(&refusal), (74, 0));
    assert_eq!(refusal.drawn, 0);
    assert!(refusal.read_by(0).contains("spiritual resources"));
    let failure = give(vec![paladin.clone(), somebody()], bad);
    assert_eq!(cost(&failure), (54, 12));
    assert!(failure.people[1].effects.is_empty());
    assert!(failure.read_by(0).contains("fail in the bestowal"));
    let without_a_class = give(vec![paladin.clone().into_monster(), somebody()], good);
    assert_eq!(cost(&without_a_class), (16, 0));
    assert!(without_a_class.people[1].effects.is_empty());
    assert!(without_a_class.read_by(0).contains("no one in your group"));

    // Two companions present give 54. The third gives the last cure and the holy message.
    paladin.affected = AffectFlags::GROUP;
    let follower = Person {
        follows: Some(0),
        affected: AffectFlags::GROUP,
        ..somebody()
    };
    let mut group = vec![
        paladin,
        somebody(),
        follower.clone(),
        follower.clone(),
        follower,
    ];
    group[1].hit_points = 1;
    group[1].conditions = Conditions::new(0, -1, 4);
    for here in [false, true] {
        group[4].place = if here { Place::Here } else { Place::Near };
        let seen = give(group.clone(), good);
        assert_eq!(cost(&seen), (16, 12));
        let other = &seen.people[1];
        assert_eq!(other.hit_points, if here { 351 } else { 251 });
        assert_eq!(other.conditions, [0, -1, 24]);
        let saves = other
            .effects
            .iter()
            .filter(|one| one[0] == 3 && one[2] == -5 && one[6] == 0);
        assert_eq!(saves.count(), 3);
        assert!(seen.read_by(0).contains("You bless "));
        assert!(seen.read_by(1).contains("blesses you!"));
        assert!(seen.read_by(2).contains("blesses "));
        assert_eq!(
            seen.read_by(1).contains("awesome feeling of holy power"),
            here
        );
    }

    // The four cures remove 200, 400, 400 and 400 hit points from the undead.
    let mut enemy = somebody().into_monster();
    enemy.is_away = true;
    enemy.race = conformance::spells::UNDEAD;
    for (points, hits, avenged) in [
        (1, 1, false),
        (300, 2, false),
        (700, 3, true),
        (1100, 4, false),
    ] {
        enemy.hit_points = points;
        enemy.avenged = avenged;
        group[1] = enemy.clone();
        let seen = give(group.clone(), good);
        let harm = seen.events.iter().filter_map(|event| match event {
            Event::Hurt {
                by: 0,
                who: 1,
                points,
                mana,
                ..
            } => Some((*points, *mana)),
            _ => None,
        });
        assert!(
            harm.eq([(200, 16), (400, 16), (400, 16), (400, 16)]
                .into_iter()
                .take(hits))
        );
        assert!(seen.people[1].room.is_none());
        assert_eq!(seen.people[0].room.is_none(), avenged);
        if !avenged {
            assert_eq!(cost(&seen), (16, 12));
        }
        assert!(!seen.read_by(0).contains("You bless "));
        assert!(!seen.read_by(2).contains("blesses "));
    }
}

/// `do_drain_mana` still draws the two dice for strength, but no skill roll against
/// this monster. The failed drain starts a fight without taking any mana.
fn drain_against_immunity(server: &mut Program) {
    let mut psi = somebody();
    psi.is_also(Class::Psionicist, 50);
    psi.knows.push((Skill::DrainMana, 100));
    let mut beast = somebody();
    beast.is_also(Class::Warrior, 20);
    beast.is_away = true;
    beast.immunity.immune = Immunities::DRAIN;
    let scene = in_a_field(vec![psi, beast.into_monster()]);
    let line = "drain person1";
    let (theirs, _) = scene.server_reads(server, line, 0);
    assert_eq!(scene.ours_reads(line, 0), theirs);
    assert_eq!(theirs.drawn, 2);
    assert_eq!(theirs.people[1].mana, i64::from(scene.people[1].mana));
    assert!(theirs.fights.contains(&(1, 0)));
}

/// Who can be hypnotized, each throw that can turn it, and the limit on followers.
fn hypnosis_at_the_limits(server: &mut Program, seldom: &mut Seldom) {
    let skill = Skill::Hypnosis;
    let mut psi = somebody();
    psi.is_also(Class::Psionicist, 50);
    psi.knows.push((skill, 100));
    let mut beast = somebody();
    beast.is_also(Class::Warrior, 20);
    beast.saving_throws = [-20; 5];
    beast.is_away = true;
    let beast = beast.into_monster();
    let line = "hypnotize person1";
    // A player in the arena can be attacked, but cannot be hypnotized.
    let mut arena = in_a_field(vec![psi.clone(), somebody()]);
    arena.flags = RoomFlags::ARENA;
    let (theirs, said) = arena.server_reads(server, line, 0);
    assert_eq!(arena.ours_reads(line, 0), theirs);
    seldom.notes(skill, &said, what_came(&arena, skill, &theirs, &said));

    // One point past a perfect skill, the one save that always fails, and both
    // sides of this monster's save. A warrior of level 20 needs to beat 16.
    // The 30 extra levels of the psionicist cancel a -6 saving throw on the monster.
    for (learned, save, roll, obeys) in [
        (false, -20, 1, false),
        (true, -20, 1, true),
        (true, -6, 16, true),
        (true, -6, 17, false),
    ] {
        let seed = (0..100_000)
            .find(|&seed| {
                let mut draws = Seeded::new(seed);
                (draws.number(1, 101) <= 100) == learned && draws.number(1, 20) == roll
            })
            .unwrap();
        let mut target = beast.clone();
        target.saving_throws = [save; 5];
        let scene = in_a_field(vec![psi.clone(), target]);
        let (theirs, said) = scene.server_reads(server, line, seed);
        assert_eq!(scene.ours_reads(line, seed), theirs);
        let came = what_came(&scene, skill, &theirs, &said);
        assert_eq!(
            came.contains(&"obeys from now on"),
            obeys,
            "save {save}, roll {roll}"
        );
        seldom.notes(skill, &said, came);
    }

    // Followers count even in another room. At fifty, CountFollowers refuses
    // before the first draw, wait or charge. At 49, try a save on either side of
    // the roll for anger. The first save gives resistance, the next immunity.
    for (many, courage, resistant) in [
        (49, 20, false),
        (49, 21, false),
        (49, 20, true),
        (49, 21, true),
        (50, 21, false),
    ] {
        let seed = (0..100_000)
            .find(|&seed| {
                let mut draws = Seeded::new(seed);
                draws.number(1, 101) <= 100
                    && draws.number(1, 20) > 1
                    && draws.number(1, 50) == courage
            })
            .unwrap();
        let mut target = beast.clone();
        if resistant {
            target.immunity.resistant = Immunities::CHARM;
        }
        let scene = with_followers(psi.clone(), target, many);
        let (theirs, said) = scene.server_reads(server, line, seed);
        assert_eq!(
            scene.ours_reads(line, seed),
            theirs,
            "{many} followers, roll {courage}"
        );
        if let Some(text) = refusal_at_limit(&scene, &theirs, many) {
            // utility.c tells the player directly, outside the skill's own lines.
            seldom.notes(skill, std::slice::from_ref(text), Vec::new());
        } else {
            let came = what_came(&scene, skill, &theirs, &said);
            let learned = if resistant {
                "is immune against such charms from now on"
            } else {
                "resists such charms from now on"
            };
            assert!(came.contains(&learned));
            assert_eq!(came.contains(&"turns on whoever tried it"), courage == 20);
            seldom.notes(skill, &said, came);
        }
    }
}

/// The same limit applies when the follower would be a newly summoned ghost.
fn phantasms_at_the_limit(server: &mut Program, seldom: &mut Seldom) {
    let (skill, line) = (Skill::PhantasmalKiller, "phantkiller");
    let mut psi = somebody();
    psi.is_also(Class::Psionicist, 50);
    psi.knows.push((skill, 100));
    let mut beast = somebody();
    beast.is_also(Class::Warrior, 20);
    beast.is_away = true;
    let beast = beast.into_monster();
    let seed = (0..100)
        .find(|&n| Seeded::new(n).number(1, 101) <= 100)
        .unwrap();
    // With no ghost in the file, the skill still costs mana. Only the player is needed
    // here, so no bystander depends on a template missing from that same file.
    let mut missing = in_a_field(vec![psi.clone()]);
    missing.kinds = Kinds::None;
    let (theirs, said) = missing.server_reads(server, line, seed);
    assert_eq!(missing.ours_reads(line, seed), theirs);
    let came = what_came(&missing, skill, &theirs, &said);
    assert!(came.contains(&"a missing phantasm costs mana but no wait"));
    seldom.notes(skill, &said, came);

    for many in [49, 50] {
        let scene = with_followers(psi.clone(), beast.clone(), many);
        let (theirs, said) = scene.server_reads(server, line, seed);
        assert_eq!(scene.ours_reads(line, seed), theirs, "{many} followers");
        if let Some(text) = refusal_at_limit(&scene, &theirs, many) {
            seldom.notes(skill, std::slice::from_ref(text), Vec::new());
        } else {
            let came = what_came(&scene, skill, &theirs, &said);
            assert!(came.contains(&"a phantasm follows them"));
            seldom.notes(skill, &said, came);
        }
    }
}

/// An ordinary save can fail even for an animal immune to charm. A failed
/// attempt costs half, whether the animal resisted or no save was needed.
fn friends_at_the_limit(server: &mut Program, seldom: &mut Seldom) {
    let skill = Skill::Befriend;
    let trained = |class, level| {
        let mut one = somebody();
        one.is_also(class, level);
        one.knows.push((skill, 100));
        one.mana = 15;
        one
    };
    let mut beast = somebody();
    beast.is_also(Class::Warrior, 2);
    beast.race = 8;
    beast.is_away = true;
    beast.immunity.immune = Immunities::CHARM;
    beast.saving_throws[4] = -20;
    beast.nature = MonsterFlags::AGGRESSIVE.with(MonsterFlags::META_AGG);
    let mut beast = beast.into_monster();
    let line = "befriend person1";
    let seed =
        |draws: fn(&mut Seeded) -> bool| (0..10_000).find(|&n| draws(&mut Seeded::new(n))).unwrap();
    let success = seed(|d| d.number(1, 101) <= 100 && d.number(1, 20) == 1);
    let ranger = trained(Class::Ranger, 10);
    for many in [49, 50] {
        let scene = with_followers(ranger.clone(), beast.clone(), many);
        let (theirs, said) = scene.server_reads(server, line, success);
        assert_eq!(scene.ours_reads(line, success), theirs, "{many} followers");
        if let Some(text) = refusal_at_limit(&scene, &theirs, many) {
            seldom.notes(skill, std::slice::from_ref(text), Vec::new());
        } else {
            let came = what_came(&scene, skill, &theirs, &said);
            assert!(came.contains(&"a friend without upkeep"));
            assert_eq!((theirs.people[0].mana, theirs.people[0].waits), (0, 24));
            seldom.notes(skill, &said, came);
        }
    }

    // A player's avian body keeps flight as well as a flag the scene gave it.
    let mut bird = somebody();
    bird.is_also(Class::Warrior, 2);
    bird.race = 10;
    bird.affected = AffectFlags::DETECT_INVISIBLE;
    let scene = in_a_field(vec![ranger, bird]);
    let (seen, _) = scene.server_reads(server, line, success);
    assert_eq!(scene.ours_reads(line, success), seen);
    let affected = seen.people[1].affected;
    assert!(affected.has(AffectFlags::FLYING));
    assert!(affected.has(AffectFlags::DETECT_INVISIBLE));
    assert!(affected.has(AffectFlags::CHARM));

    // Only success replaces the animal's former leader. A roll of 101 fails
    // without a save. After a successful save, a two attacks and a three does not.
    let missed = seed(|d| d.number(1, 101) == 101 && d.number(1, 100) > 2);
    let quiet = seed(|d| d.number(1, 101) <= 100 && d.number(1, 20) > 1 && d.number(1, 100) == 3);
    let angry = seed(|d| d.number(1, 101) <= 100 && d.number(1, 20) > 1 && d.number(1, 100) == 2);
    let druid = trained(Class::Druid, 2);
    beast.follows = Some(2);
    let mut scene = in_a_field(vec![druid, beast, somebody()]);
    for (roll, draws) in [(missed, 2), (quiet, 3), (angry, 3), (success, 2)] {
        let (seen, said) = scene.server_reads(server, line, roll);
        assert_eq!(scene.ours_reads(line, roll), seen, "seed {roll}");
        seldom.notes(skill, &said, what_came(&scene, skill, &seen, &said));
        let wins = roll == success;
        let (actor, animal) = (&seen.people[0], &seen.people[1]);
        assert_eq!(
            (actor.mana, actor.waits, seen.drawn),
            (if wins { 0 } else { 8 }, 24, draws)
        );
        assert_eq!(animal.leader, if wins { 0 } else { 2 });
        assert_eq!(animal.affected.has(AffectFlags::CHARM), wins);
        assert!(animal.effects.is_empty());
        assert_eq!(
            animal.nature,
            if wins {
                MonsterFlags::SENTINEL
            } else {
                scene.people[1].nature
            }
        );
        let reply = seen.read_by(0);
        assert_eq!(reply.contains("You make friends with"), wins);
        assert_eq!(seen.read_by(2).contains("and is successful!"), wins);
        assert_eq!(
            reply.contains("get attacked for your efforts!"),
            roll == angry
        );
        assert_eq!(
            reply.contains("are unsuccesful."),
            roll == quiet || roll == missed
        );
        let attacked = seen.events.windows(2).any(|events| {
            matches!(
                events,
                [
                    Event::Hates { who: 1, whom: 0 },
                    Event::Attacked { who: 1, whom: 0 }
                ]
            )
        });
        assert_eq!(attacked, roll == angry);
        assert_eq!(seen.fights.contains(&(1, 0)), roll == angry);
    }

    // The very roll that won the animal over cannot take it from a charm.
    scene.people[1].under.push(CHARMED);
    let (seen, said) = scene.server_reads(server, line, success);
    assert_eq!(scene.ours_reads(line, success), seen);
    assert!(seen.read_by(0).contains("already someone's friend!"));
    let (actor, animal) = (&seen.people[0], &seen.people[1]);
    assert_eq!((actor.mana, actor.waits, seen.drawn), (15, 0, 0));
    assert_eq!(animal.leader, 2);
    assert!(animal.affected.has(AffectFlags::CHARM));
    seldom.notes(skill, &said, Vec::new());
}

fn with_followers(user: Person, target: Person, many: usize) -> Scene {
    let mut people = vec![user, target.clone()];
    let follower = Person {
        place: Place::Near,
        follows: Some(0),
        ..target
    };
    people.extend(std::iter::repeat_n(follower, many));
    in_a_field(people)
}

/// `CountFollowers` refuses the skill before the first draw, wait or charge.
fn refusal_at_limit<'a>(scene: &Scene, seen: &'a Seen, many: usize) -> Option<&'a String> {
    let by = &seen.people[0];
    assert_eq!(seen.drawn == 0, many == 50);
    assert_eq!(by.waits == 0, many == 50);
    assert_eq!(by.mana == i64::from(scene.people[0].mana), many == 50);
    if many != 50 {
        return None;
    }
    let [Event::Reads { who: 0, text }] = &seen.events[..] else {
        panic!("expected the refusal alone, got {:?}", seen.events);
    };
    Some(text)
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
    let gets = |who: usize, skill: Skill| {
        let was = scene.people[who]
            .under
            .iter()
            .any(|(under, ..)| *under == skill);
        !was && seen.people[who]
            .effects
            .iter()
            .any(|effect| effect[0] == i64::from(skill.number()))
    };
    let is_given = |who: usize| gets(who, skill);
    // Whom the user holds by it.
    let held = { seen.holds.iter() }.find(|(who, _)| *who == 0 && !before.holds);
    let held = held.map(|(_, whom)| *whom as usize);
    let was_held = |whom: i64| {
        let mut all = scene.people.iter();
        all.any(|one| one.holds && one.fights.map(|whom| whom as i64) == Some(whom))
    };
    let others = 1..scene.people.len();
    let more_blows = |who: usize| {
        let now = seen.blows.iter().find(|(one, _)| *one == who as i64);
        now.map_or(0, |(_, more)| *more) - i64::from(scene.people[who].blows)
    };
    let by_hand = [AffectFlags::HIDE, AffectFlags::SNEAK, AffectFlags::BERSERK];
    let hurt = |is_so: &dyn Fn(i64, i64, i64) -> bool| {
        (seen.events.iter()).any(|event| {
            matches!(event, Event::Hurt { by, who, points, .. } if is_so(*by, *who, *points))
        })
    };
    let hurts = hurt(&|by, _, points| by == 0 && points > 0);
    let hurts_themselves = hurt(&|by, who, _| by == 0 && who == 0);
    let hit = seen.events.iter().filter_map(|event| match event {
        Event::Hurt {
            by: 0, who, points, ..
        } if *who > 0 => Some(*points),
        _ => None,
    });
    let hit: Vec<_> = hit.collect();
    let is_new = !seen.built.is_empty();
    let is_left = |who: &Person| who.follows == Some(0);
    let on_the_floor = (scene.things.iter().zip(&seen.things))
        .any(|(was, is)| matches!(was.at, At::Worn(0, _) | At::Carried(0)) && is.at[0] == -2);
    let has_now = |flag: &AffectFlags| after.affected.has(*flag) && !before.affected.has(*flag);
    // What the driver tells of the blows and of who begins to fight, in the order in which it happens.
    let struck = seen.events.iter().filter_map(|event| match event {
        Event::Struck { by: 0, who, with } => Some((*who, *with)),
        _ => None,
    });
    let struck: Vec<_> = struck.collect();
    let turns = seen.events.iter().filter_map(|event| match event {
        Event::Attacked { who, whom } => Some((*who, *whom)),
        _ => None,
    });
    let turns: Vec<_> = turns.collect();
    let on_them = { turns.iter() }.filter(|(who, whom)| *who != 0 && *whom == 0);
    let on_them = on_them.count();
    let fights = |pair: &(i64, i64)| seen.fights.contains(pair);
    let is_brawl = IN_A_BRAWL.contains(&skill);
    let is_diverted = skill == Skill::Divert && turns.len() == 2;
    let says = |start: &str| said.iter().any(|text| text.starts_with(start));
    let falls = |slot: Slot| {
        (scene.things.iter().zip(&seen.things)).any(|(was, is)| {
            matches!(was.at, At::Worn(who, at) if who > 0 && at == slot) && is.at[0] == -2
        })
    };
    let is_healed = |least: i32| {
        (0..scene.people.len()).any(|who| {
            let (was, is) = (&scene.people[who], &seen.people[who]);
            was.alignment >= least && is.hit_points > was.hit_points.into()
        })
    };
    let is_whole = (0..scene.people.len()).any(|who| {
        let (was, is) = (&scene.people[who], seen.people[who].hit_points);
        is > was.hit_points.into() && is >= was.most.hit_points.into()
    });
    [
        ("a distant vision", seen.events.iter().any(|e| {
            matches!(e, Event::Scries { who: 0, room } if *room != Place::Here.room().0)
        })),
        ("the target is immortal", says("Your mind is not strong enough.") && seen.drawn == 0),
        ("the window stays closed", says("You cannot open a window") && after.waits > 0),
        ("the target cannot be found", says("You can't sense that person") && seen.drawn == 0),
        ("a pair opens", seen.built.len() == 2),
        ("the traveller is here", says("That would be a waste of energy")),
        ("blocked before drawing", says("An unseen force prevents") && seen.drawn == 0),
        ("the gate was not found", says("Gateways are currently")),
        ("no concentration", says("You lose your concentration and fail to open")),
        ("a trade leaves five", after.hit_points == 5 && after.mana == i64::from(before.mana) + 10),
        ("the energy is lost", says("You try to canibalize") && after.hit_points == 5 && after.mana == i64::from(before.mana)),
        ("refuses too much energy", says("Your mind cannot handle that much") && before.hit_points == 800_000_005),
        ("cannot spend the fifth", says("You don't have enough physical stamina")),
        ("spends zero", seen.drawn == 1 && after.hit_points == i64::from(before.hit_points)),
        ("needs a number", says("Please include a number")),
        ("refuses a negative amount", says("nice try bozo")),
        ("a blessing costs half", says("You fail in the bestowal") &&
            before.mana - i16::from(before.level() / 2) == after.mana as i16),
        ("the blessing costs a life", hit.len() == 1 && seen.people.get(1).is_some_and(|one| one.room.is_none()) && after.room.is_some()),
        ("the blessing costs both lives", !hit.is_empty() && seen.people.get(1).is_some_and(|one| one.room.is_none()) && after.room.is_none()),
        ("the last gift", hit.len() == 4 && says("An awesome feeling of holy power")),
        ("no gift or wait", says("There's no one in your group to bless") && after.waits == 0),
        ("gets mana", after.mana > before.mana.into()),
        (
            "somebody resists, and loses some of it",
            others.clone().any(|who| {
                let was = &scene.people[who];
                was.immunity.resistant.has(Immunities::DRAIN)
                    && seen.people[who].mana < was.mana.into()
            }),
        ),
        ("heals somebody", is_healed(-1_000) && !is_healed(350)),
        ("heals somebody good", is_healed(350)),
        ("heals all wounds", is_whole),
        (
            "a phantasm follows them",
            { seen.built.iter() }.any(|built| built.kind == 29600) && { seen.people.last() }
                .is_some_and(|last| last.leader == 0),
        ),
        (
            "a missing phantasm costs mana but no wait",
            scene.kinds == Kinds::None
                && before.body == Body::Player
                && !before.is_god
                && !before.is_away
                && says("This skill is experiencing technical difficulty.")
                && seen.built.is_empty()
                && i64::from(before.mana) - after.mana == i64::from(skill.terms().mana)
                && after.waits == 0,
        ),
        (
            "paralyses somebody",
            others.clone().any(|who| {
                let paralysis = AffectFlags::PARALYSIS;
                !scene.people[who].affected.has(paralysis)
                    && seen.people[who].affected.has(paralysis)
            }),
        ),
        (
            "the stab goes in",
            struck.iter().any(|(_, with)| *with == 48),
        ),
        (
            "it is a blow like any other",
            is_brawl && struck.iter().any(|(_, with)| *with == -1),
        ),
        (
            "nobody is struck",
            skill == Skill::Circle && !turns.is_empty() && struck.is_empty(),
        ),
        (
            "whoever was stabbed turns on them",
            struck.iter().any(|(who, _)| turns.contains(&(*who, 0))),
        ),
        (
            "whoever was stabbed goes on with another fight",
            (struck.iter())
                .any(|(who, _)| (seen.fights.iter()).any(|(one, whom)| one == who && *whom != 0)),
        ),
        (
            "whoever was stabbed dies of it",
            (struck.iter()).any(|(who, _)| seen.people[*who as usize].room.is_none()),
        ),
        (
            "whoever stabs dies of it",
            is_brawl && !struck.is_empty() && after.room.is_none(),
        ),
        (
            "whoever was stabbed is held",
            struck.iter().any(|(who, _)| was_held(*who)),
        ),
        (
            "fights nobody any more",
            others.clone().any(|who| {
                let fought = scene.people[who].fights.is_some();
                fought && !seen.fights.iter().any(|(one, _)| *one == who as i64)
            }),
        ),
        (
            "is told to fight, and does already",
            (turns.iter()).any(|(who, _)| scene.people[*who as usize].fights.is_some()),
        ),
        ("holds somebody from now on", held.is_some()),
        (
            "holds one who cannot fight back",
            held.is_some_and(|whom| scene.people[whom].hit_points < 1),
        ),
        (
            "whoever is held has held another one",
            held.is_some_and(|whom| scene.people[whom].holds),
        ),
        (
            "is blind",
            (others.clone()).any(|who| gets(who, Skill::Blindness)),
        ),
        (
            "whoever lies there does not strike back",
            says("You fail to stun") && !hurt(&|_, who, _| who == 0),
        ),
        ("has more blows", more_blows(0) > 0),
        (
            "the other one has more blows",
            others.clone().any(|who| more_blows(who) > 0),
        ),
        (
            "the other one has fewer blows",
            others.clone().any(|who| more_blows(who) < 0),
        ),
        (
            "reads how much it hurts",
            (seen.events.iter())
                .any(|event| matches!(event, Event::Reads { who: 0, text } if text.contains("-="))),
        ),
        ("the enemy turns on whoever helps", on_them == 1),
        ("two at least turn on whoever helps", on_them > 1),
        (
            "to help makes them better",
            after.alignment > before.alignment.into(),
        ),
        (
            "to help makes them worse",
            after.alignment < before.alignment.into(),
        ),
        (
            "does what the bard suggests",
            seen.events
                .iter()
                .any(|event| matches!(event, Event::Obeys { who: 1, .. })),
        ),
        (
            "the two fight each other",
            is_diverted && turns.iter().all(fights),
        ),
        (
            "one of the two goes on with another fight",
            is_diverted && !turns.iter().all(fights),
        ),
        ("is stunned", others.clone().any(is_given)),
        (
            "keeps their balance",
            says("You quickly regain your balance"),
        ),
        (
            "runs from the blow",
            { seen.events.iter() }.any(|event| match event {
                Event::Shown { who, .. } => seen.people[*who as usize].room == Some(2),
                _ => false,
            }),
        ),
        (
            "falls down themselves",
            before.position == Position::Standing && after.position == Position::Sitting as i64,
        ),
        (
            "misses them and fights them",
            says("You fail your kick") && turns.iter().any(|(who, _)| *who == 0),
        ),
        (
            "a monk names nobody they may kick",
            says("You can't attack that person."),
        ),
        ("a monk falls down", says("You attempt to kick ")),
        ("a weapon falls down", falls(Slot::Wielded)),
        ("what was loaded falls with it", falls(Slot::Loaded)),
        (
            "there is no weapon",
            says("You try to disarm") && !falls(Slot::Wielded) && turns.is_empty(),
        ),
        (
            "a monster turns on them",
            [Skill::Disarm, Skill::Feint, Skill::Fury].contains(&skill) && on_them == 1,
        ),
        (
            "a friend without upkeep",
            skill == Skill::Befriend && others.clone().any(|who| {
                let one = &seen.people[who];
                one.leader == 0
                    && scene.people[who].follows != Some(0)
                    && one.affected.has(AffectFlags::CHARM)
                    && !is_given(who)
            }),
        ),
        (
            "an animal attacks",
            skill == Skill::Befriend && seen.events.iter().any(|event| {
                matches!(event, Event::Hates { who, whom: 0 } if turns.contains(&(*who, 0)))
            }),
        ),
        (
            "obeys from now on",
            others
                .clone()
                .any(|who| seen.people[who].leader == 0 && is_given(who)),
        ),
        (
            "turns on whoever tried it",
            (seen.events.iter())
                .any(|event| matches!(event, Event::StruckBack { who, whom: 0 } if *who != 0))
                && skill == Skill::Hypnosis,
        ),
        (
            "resists such charms from now on",
            others.clone().any(|who| {
                let (was, is) = (scene.people[who].immunity, seen.people[who].resistant);
                is.has(Immunities::CHARM) && !was.resistant.has(Immunities::CHARM)
            }),
        ),
        (
            "is immune against such charms from now on",
            others.clone().any(|who| {
                let (was, is) = (scene.people[who].immunity, seen.people[who].immune);
                is.has(Immunities::CHARM) && !was.immune.has(Immunities::CHARM)
            }),
        ),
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
        (
            "hurts two at least",
            hit.len() > 1 && hit.iter().all(|points| *points > 0),
        ),
        (
            "hurts one half as much",
            hit.iter()
                .any(|points| *points > 0 && hit.contains(&(points / 2))),
        ),
        (
            "nobody is there to be hurt",
            seen.drawn > 0 && hit.is_empty(),
        ),
        ("is hurt as well", hurts_themselves && after.room.is_some()),
        (
            "dies of their own shards",
            hurts_themselves && after.room.is_none(),
        ),
        (
            "throws somebody down",
            others.clone().any(|who| {
                let sits = Position::Sitting;
                scene.people[who].position != sits && seen.people[who].position == sits as i64
            }),
        ),
        ("is struck back", hurt(&|_, who, _| who == 0)),
        (
            "a weapon breaks",
            (seen.events.iter()).any(
                |event| matches!(event, Event::Reads { text, .. } if text.contains("snaps into")),
            ),
        ),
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
        ("a new shape", is_new && before.body == Body::Player),
        ("out of another shape", is_new && before.is_shape()),
        ("their things fall", is_new && on_the_floor),
        (
            "their coins fall",
            is_new && seen.things.len() > scene.things.len(),
        ),
        ("their fight ends", is_new && before.fights.is_some()),
        (
            "nobody follows them",
            is_new && scene.people.iter().any(is_left),
        ),
        ("they follow no longer", is_new && before.follows.is_some()),
        (
            "what is upon them comes along",
            is_new && !seen.people[scene.people.len()].effects.is_empty(),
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
