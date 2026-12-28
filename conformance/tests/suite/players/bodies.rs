//! A save says the same of somebody in whatever body they are: each part of it comes from the body that
//! has it. `shapes` compares such a save with that of the C++ server.

use game::calendar::UnixTime;
use game::effects::change::Change;
use game::effects::lasting::{Effect, Lasts};
use game::world::live::money::{CannotPay, Outside, Purse};
use game::world::live::{Condition, Place, Things};
use game::world::making::exact_item;
use game::world::number::{MonsterNumber, RoomNumber};

use super::*;

/// The hour of all that happens. The most hit points of a player change with their age.
const AT: UnixTime = UnixTime(LEFT.1 as i64);

/// What comes to somebody while they are in another body.
#[derive(Clone, Copy, Debug)]
enum Comes {
    PaysMana(i32),
    PaysMovement(i32),
    Condition(Condition, i32),
    Begins(Skill, i16, i64),
    /// So many percent of the hit points that are left.
    Loses(i32),
    Gets,
    FindsGold(u32),
}

#[derive(Clone, Debug)]
struct Case {
    save: Save,
    /// One of all kinds of monsters, for the other body.
    kind: usize,
    comes: Vec<Comes>,
}

fn case(g: &mut Source) -> Case {
    let comes = |g: &mut Source| {
        let condition = *g.pick(&[Condition::Drunk, Condition::Full, Condition::Quenched]);
        let spell = *g.pick(&[Skill::Armor, Skill::Bless, Skill::Invisibility]);
        match g.int(0..7) {
            0 => Comes::PaysMana(g.int(1..=50)),
            1 => Comes::PaysMovement(g.int(1..=50)),
            2 => Comes::Condition(condition, *g.pick(&[-5, -1, 1, 5])),
            3 => Comes::Begins(spell, g.int(1..=40), g.int(-9..=9)),
            4 => Comes::Loses(g.int(1..=90)),
            5 => Comes::Gets,
            _ => Comes::FindsGold(g.int(1..=1_000)),
        }
    };
    Case {
        save: named(character(g), NAME),
        kind: g.int(0..usize::MAX),
        comes: (0..g.int(1..=6)).map(|_| comes(g)).collect(),
    }
}

fn happens(world: &mut World, body: CharacterId, what: Comes) {
    match what {
        Comes::PaysMana(cost) => world.pay_mana(body, cost),
        Comes::PaysMovement(cost) => world.pay_movement(body, cost),
        Comes::Condition(which, by) => {
            let _ = world.gain_condition(body, which, by);
        }
        Comes::Begins(spell, left, by) => {
            let armor = Change {
                on: 17,
                by,
                flags: 0,
            };
            world.effects_mut(body).unwrap().begin(Effect {
                of: spell.number().cast_signed(),
                left,
                change: armor,
                lasts: Lasts::Hours,
                bonus: 0,
                caster: None,
            });
        }
        Comes::Loses(percent) => {
            let left = world.character(body).unwrap().life().hit_points();
            assert!(world.hurt(body, left.max(0) * percent / 100).is_none());
        }
        Comes::Gets => {
            let sword = world.item_kinds().find(ItemNumber(3022)).unwrap();
            let sword = exact_item(sword, &mut Lowest);
            world.add_item(sword, Place::Carried(body)).unwrap();
        }
        Comes::FindsGold(coins) => {
            let from = Purse::Outside(Outside::New);
            world.pay(from, Purse::Hand(body), coins).unwrap();
        }
    }
}

/// What a change of body leaves as it is. All fields are in it but for two, so that a new one is
/// compared by itself.
fn whatever_the_body(save: &Save) -> (Save, Vec<conformance::save::Item>) {
    let objects = save.objects.iter().map(|object| Object {
        // Whoever changes their body takes off what they wear, and carries it then.
        position: 0,
        ..object.clone()
    });
    let mut save = Save {
        objects: objects.collect(),
        ..save.clone()
    };
    // What is carried is in another order, too.
    let items = save.items().unwrap();
    save.objects.clear();
    // The new body has the same part of its most, in whole points. `effects::bodies` compares how many.
    save.points.hit = 0;
    (save, items)
}

/// A world with all kinds of things, and those of monsters that can be in it. No zone sleeps, so
/// everybody can come as they are.
fn all_kinds() -> (World, Vec<MonsterNumber>) {
    let mut world = shipped_items(&[RoomNumber::STORAGE]);
    for zone in &mut world.zones {
        zone.can_swap = false;
    }
    let all = &shipped().monsters;
    world.monsters = all.clone();
    // What is out of order in its file cannot be found, and there is none in the game.
    let kinds = all.iter().map(|kind| kind.number);
    let kinds = kinds.filter(|kind| all.find(*kind).is_some()).collect();
    (World::new(world), kinds)
}

fn arrives(world: &mut World, save: &Save) -> CharacterId {
    let file = game::save::read(&save.encode()).unwrap().exact().unwrap();
    let entered = enter(
        &mut parts(world, &mut Lowest),
        arrival(NAME.as_bytes()),
        file,
    );
    entered.who
}

/// Both bodies give the same save.
fn saved(world: &mut World, bodies: [CharacterId; 2]) -> Save {
    let [one, other] = bodies.map(|body| {
        let saved = save(world, body, LEFT.0, AT.0).unwrap();
        plain(saved.save.save())
    });
    assert_eq!(one, other);
    one
}

/// In a shape they are saved as they were in their own body, and back in that just as they were in the
/// shape, whatever came to them there. Everything else that belongs to the shape is not in it.
#[test]
fn a_save_is_the_same_in_a_shape() {
    let (mut world, kinds) = all_kinds();
    let outcomes = [
        "with things",
        "under an effect",
        "hurt",
        "a new effect",
        "a new thing",
        "richer",
        "hungrier or fuller",
    ];
    reaches(&outcomes, 1_000, case, |case| {
        let own = arrives(&mut world, &case.save);
        let first = saved(&mut world, [own, own]);
        let kind = kinds[case.kind % kinds.len()];
        let shape = world.new_monster(kind, AT, &mut Lowest).unwrap();
        let _ = world.take_shape(own, shape, AT).unwrap();
        let there = saved(&mut world, [own, shape]);
        assert_eq!(whatever_the_body(&there), whatever_the_body(&first));

        for what in &case.comes {
            happens(&mut world, shape, *what);
        }
        let later = saved(&mut world, [own, shape]);
        let _ = world.come_back(shape, AT).unwrap();
        let back = saved(&mut world, [own, own]);
        assert_eq!(back, later);

        cover(!first.objects.is_empty(), "with things");
        cover(!first.affects.is_empty(), "under an effect");
        cover(later.points.hit < there.points.hit, "hurt");
        cover(later.affects.len() > there.affects.len(), "a new effect");
        cover(later.objects.len() > there.objects.len(), "a new thing");
        cover(later.points.gold > there.points.gold, "richer");
        cover(later.conditions != there.conditions, "hungrier or fuller");
        leaves(&mut world, own, LEFT.0, AT.0);
        assert_eq!(world.characters().count() + world.items().count(), 0);
    });
}

/// Nothing of a monster that a god has borrowed is in their save, whatever it has and whatever comes
/// to it.
#[test]
fn a_save_has_nothing_of_a_borrowed_monster() {
    let (mut world, kinds) = all_kinds();
    let outcomes = ["the monster has things", "the monster has effects"];
    reaches(&outcomes, 1_000, case, |case| {
        let own = arrives(&mut world, &case.save);
        let first = saved(&mut world, [own, own]);
        let kind = kinds[case.kind % kinds.len()];
        let monster = world.new_monster(kind, AT, &mut Lowest).unwrap();
        world.borrow(own, monster).unwrap();
        assert_eq!(saved(&mut world, [own, monster]), first);
        for what in &case.comes {
            happens(&mut world, monster, *what);
        }
        assert_eq!(saved(&mut world, [own, monster]), first);
        let _ = world.come_back(monster, AT).unwrap();
        assert_eq!(saved(&mut world, [own, own]), first);

        let is = world.character(monster).unwrap();
        let has_effects = !is.causes().effects().list().is_empty();
        let has_things = world.items_in(Place::Carried(monster)).next().is_some();
        cover(has_things, "the monster has things");
        cover(has_effects, "the monster has effects");
        let _ = world.extract_character(monster, Things::Go).unwrap();
        leaves(&mut world, own, LEFT.0, AT.0);
        assert_eq!(world.characters().count() + world.items().count(), 0);
    });
}

/// The body of a god who is away in a monster is saved, as `force` can ask for, and that of a player
/// who has a shape is not: it has nothing while it waits. The story `gods` does the first in both
/// servers.
#[test]
fn a_body_has_a_save_unless_all_is_with_the_shape() {
    let (mut world, kinds) = all_kinds();
    let mut player = plain_character(NAME);
    (player.points.gold, player.points.bank) = (91, 41);
    let own = arrives(&mut world, &player);
    let other = world.new_monster(kinds[0], AT, &mut Lowest).unwrap();
    let have_saves = |world: &World| [own, other].map(|body| world.has_a_save(body));
    assert_eq!(
        have_saves(&world),
        [true, false],
        "nobody is in the monster"
    );

    world.borrow(own, other).unwrap();
    assert_eq!(have_saves(&world), [true, true], "a god has borrowed it");
    let before = saved(&mut world, [own, other]);
    let previous = world.plays_from(other, b"here.invalid").unwrap();
    assert!(previous.0.as_bytes() == before.hostname);
    assert!(saved(&mut world, [own, other]).hostname == b"here.invalid");
    let _ = world.come_back(other, AT).unwrap();
    assert_eq!(have_saves(&world), [true, false], "the god is back");

    let _ = world.take_shape(own, other, AT).unwrap();
    assert_eq!(have_saves(&world), [false, true], "it is a shape");

    // A visible amount on the waiting body gives it no second purse.
    let bank = Purse::Bank(own);
    let waiting = Purse::Hand(own);
    let hand = Purse::Hand(other);
    assert_eq!(world.pay(waiting, bank, 1), Err(CannotPay::TooLittle));
    world.pay(hand, bank, 11).unwrap();
    let now = saved(&mut world, [own, other]);
    assert_eq!((now.points.gold, now.points.bank), (80, 52));
    assert_eq!(world.pay(waiting, bank, 1), Err(CannotPay::TooLittle));
    assert_eq!(world.gold_in(hand), Some(80));
    let _ = world.come_back(other, AT).unwrap();
    assert_eq!(world.gold_in(waiting), Some(80));

    let store = world.find_room(RoomNumber::STORAGE).unwrap();
    let _ = world.enter(own, store).unwrap();
    assert!(!world.has_a_save(own), "a god stands in the store");
}
