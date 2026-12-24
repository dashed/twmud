//! Players in the shape of a monster, and gods in one that they have borrowed: in the whole C++
//! server, and for the scenes of other tests.

use conformance::effects::rust::somebody;
use conformance::land::Character;
use conformance::movement::flag::{ACT_ISNPC, ACT_POLYSELF};
use conformance::places::{Lowest, MONSTER, definitions};
use conformance::session::login;
use conformance::world::NOW;
use ephyra::Source;
use game::effects::change::Change;
use game::effects::lasting::{Effect, Lasts};
use game::skills::Skill;
use game::world::flags::AffectFlags;
use game::world::live::{CannotChange, Player, World};

const STUNNED: i64 = 3;
const STANDING: i64 = 8;

/// Some of the monsters are in truth somebody else, so likely if there is one: a player who has taken
/// their shape, or one who acts in them. The first of all, who often looks, is in no shape. Whoever
/// has one waits in this room, or nowhere.
pub fn some_in_another_body(
    g: &mut Source,
    characters: &mut [Character],
    likely: f64,
    store: Option<usize>,
) {
    let mut away = Vec::new();
    for body in 1..characters.len() {
        let is_monster = |who: &Character| who.body & ACT_ISNPC != 0;
        let is_one_of_many = |who: &Character| who.like == Some(body);
        let is_free = |who: &usize| !is_monster(&characters[*who]) && !away.contains(who);
        let players: Vec<usize> = (0..body).filter(is_free).collect();
        let is = &characters[body];
        let is_like_another = is.like.is_some() || characters.iter().any(is_one_of_many);
        if !is_monster(is) || is_like_another || players.is_empty() || !g.bool_with(likely) {
            continue;
        }
        let own = *g.pick(&players);
        away.push(own);
        match own == 0 || g.bool() {
            true => characters[body].shape_of = Some(own),
            false => takes_shape(characters, own, body, store),
        }
    }
}

/// One of them has the shape of another, who is a monster, and waits in this room or nowhere. They are
/// under nothing. The shape has what goes along from one body into the other.
pub fn takes_shape(characters: &mut [Character], own: usize, body: usize, store: Option<usize>) {
    let waits = Character {
        room: store,
        affected: 0,
        more: 0,
        under: Vec::new(),
        mount: None,
        opponent: None,
        hit_points: None,
        ..characters[own].clone()
    };
    let shape = &mut characters[body];
    shape.shape_of = Some(own);
    shape.body |= ACT_POLYSELF;
    (shape.classes, shape.level) = (waits.classes, waits.level);
    shape.alignment = waits.alignment;
    if let (Some(of), Some(their)) = (&mut shape.vitals, &waits.vitals) {
        (of.mana, of.movement) = (their.mana, their.movement);
        (of.drunk, of.full, of.quenched) = (their.drunk, their.full, their.quenched);
        of.meditation = their.meditation;
    }
    // Files have monsters that lie there wounded with all their hit points. No shape does.
    if shape.position <= STUNNED && shape.hit_points.is_none_or(|left| left > 0) {
        shape.position = STANDING;
    }
    characters[own] = waits;
}

/// Whether this is the own body of somebody who has another shape.
pub fn waits(characters: &[Character], who: usize) -> bool {
    let is_shape = |other: &Character| other.body & ACT_POLYSELF != 0;
    let mut others = characters.iter();
    others.any(|other| other.shape_of == Some(who) && is_shape(other))
}

/// Who follows whom belongs to the body that was seen. Nobody takes a shape before all of it has ended,
/// and nothing of it goes back with them: not whom they followed as a shape, nor what had charmed
/// them. Who followed the shape is told that they follow nobody now.
#[test]
fn nobody_comes_out_of_a_shape_in_company() {
    let mut world = World::new(definitions().clone());
    let new = somebody(&mut world);
    let own = world.enter_player(login("Somebody"), new, Player::default());
    let kind = |world: &mut World| world.new_monster(MONSTER, NOW, &mut Lowest).unwrap();
    let [shape, leader, pet] = [(); 3].map(|()| kind(&mut world));

    world.follow(own, leader).unwrap();
    let refused = world.take_shape(own, shape, NOW);
    assert_eq!(refused.err(), Some(CannotChange::InCompany));
    world.stop_following(own);
    world.follow(pet, own).unwrap();
    let refused = world.take_shape(own, shape, NOW);
    assert_eq!(refused.err(), Some(CannotChange::InCompany));
    world.stop_following(pet);
    let _ = world.take_shape(own, shape, NOW).unwrap();

    world.follow(shape, leader).unwrap();
    world.follow(pet, shape).unwrap();
    world.effects_mut(shape).unwrap().begin(Effect {
        of: Skill::Hypnosis.number().cast_signed(),
        left: 9,
        change: Change {
            flags: AffectFlags::CHARM.0.cast_signed(),
            ..Change::default()
        },
        lasts: Lasts::Hours,
        bonus: 0,
        caster: Some(leader),
    });
    let is_charmed = |world: &World, who| {
        let flags = world.flags_of(who).unwrap();
        flags.affected.has(AffectFlags::CHARM)
    };
    assert!(is_charmed(&world, shape));
    let back = world.come_back(shape, NOW).unwrap();
    assert_eq!(back.from.unwrap().left.followers, [pet]);
    assert!(!is_charmed(&world, own));
    assert_eq!([own, pet].map(|who| world.leader(who)), [None; 2]);
    assert_eq!(world.check(), Vec::<String>::new());
}
