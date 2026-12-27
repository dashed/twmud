//! The troglodytes call on their god. The shaman is a cleric the rest of the time.

use super::Procedure;
use crate::carrying;
use crate::commands::Whose;
use crate::effects::race::{self, TROGLODYTE};
use crate::fight::{Blow, gets_up};
use crate::find::{People, Things, Wanted, item, person};
use crate::following::Obeying;
use crate::leaving::{self, Leaver};
use crate::movement::come_into;
use crate::newcomers;
use crate::random::Random;
use crate::sight::can_see;
use crate::sounds::is_deaf;
use crate::telling::{Act, Telling, To};
use crate::world::live::{CharacterId, Gone, Kind, RoomId};
use crate::world::number::MonsterNumber;

use super::abilities::Scene;

pub(super) const GOLGAR: i32 = 21124;

#[derive(Clone, Copy)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
struct Guest {
    player: bool,
    visible: bool,
    level: u8,
    race: i16,
}

fn guests(
    scene: &impl Scene,
    who: CharacterId,
    room: RoomId,
) -> impl Iterator<Item = (CharacterId, Guest)> {
    let world = scene.world();
    world.people(room).filter_map(move |other| {
        let is = world.character(other)?;
        Some((
            other,
            Guest {
                player: is.kind() == Kind::Player,
                visible: can_see(scene, who, other),
                level: is.life().level(),
                race: is.traits().race,
            },
        ))
    })
}

fn for_the_pot<T>(mut seen: impl Iterator<Item = (T, Guest)>) -> Option<T> {
    seen.find(|(_, g)| !g.player && race::is_animal(g.race) && g.visible)
        .map(|(who, _)| who)
}

/// The cook attacks before looking for a corpse. Even a failed attempt
/// to get it is followed by the order to put a corpse in the pot.
pub(super) fn cooks(
    scene: &mut (impl Scene + carrying::Scene + Obeying),
    who: CharacterId,
) -> Result<Procedure, Gone> {
    let world = scene.world();
    let here = world.still_there(who)?;
    let Some(room) = world.room_of(who).filter(|_| world.is_awake(who)) else {
        return Ok(Procedure::GoesOn(here));
    };
    if world.opponent(who).is_some() {
        gets_up(scene, who);
        return Ok(Procedure::GoesOn(here));
    }
    let animal = for_the_pot(guests(scene, who, room));
    if let Some(animal) = animal {
        if !is_deaf(scene.world(), who) {
            let text = "$n cackles 'Something else for the pot!'";
            scene.act(&Act::new(text, who), To::Room);
        }
        return scene
            .strikes(who, animal, Blow::Plain)
            .map(Procedure::Everything);
    }
    if item(scene, who, Wanted::read(b"corpse"), Things::OnTheFloor).is_none() {
        return Ok(Procedure::GoesOn(here));
    }
    // semguard: -commands-through-interpret -- the cook calls do_get directly before giving the put order
    carrying::get(scene, who, b"corpse");
    scene.world().still_there(who)?;
    let text = "$n cackles 'Into the soup with it!'";
    scene.act(&Act::new(text, who), To::Room);
    scene.does(who, b"put corpse pot", Whose::HANDED_ON);
    scene.world().still_there(who).map(Procedure::Everything)
}

fn needs_help(mut guests: impl Iterator<Item = Guest>) -> bool {
    guests.any(|other| other.player && other.level > 20 && other.visible)
}

/// The intruder may be somebody else than the one the shaman fights.
/// When the god is there, even a silent turn takes the place of a spell.
pub(super) fn calls(scene: &mut impl Scene, who: CharacterId) -> bool {
    if scene.world().opponent(who).is_none() || scene.random().number(0, 3) != 0 {
        return false;
    }
    let world = scene.world();
    let Some(room) = world.room_of(who) else {
        return false;
    };
    let guests = guests(scene, who, room).map(|(_, one)| one);
    if !needs_help(guests) {
        return false;
    }
    if person(scene, who, Wanted::read(b"golgar"), People::Here).is_some() {
        if scene.random().number(0, 2) == 0 {
            let words = "$n shouts 'Now you will die!'";
            scene.act(&Act::new(words, who), To::Room);
        }
        return true;
    }
    let words = "$n screams 'Golgar, I summon thee to aid thy servants!'";
    scene.act(&Act::new(words, who), To::Room);
    if scene.random().number(0, 8) == 0 {
        scene.act(
            &Act::new("There is a blinding flash of light!", who),
            To::Room,
        );
        if let Some(god) = newcomers::monster_or_log(scene, MonsterNumber(GOLGAR)) {
            let came = come_into(scene, god, room);
            debug_assert!(came.is_ok(), "the shaman is in the room");
        }
    }
    true
}

/// Somebody fighting in Golgar's room. A shape is a monster on either side.
#[derive(Clone, Copy)]
struct Clash<T> {
    monster: bool,
    race: i16,
    against_player: bool,
    foe: T,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Why {
    Summoned,
    Messenger,
    People,
}

fn protects<T>(
    shaman: Option<(T, Option<T>)>,
    mut others: impl Iterator<Item = Clash<T>>,
) -> Option<(T, Why)> {
    match shaman {
        Some((_, Some(foe))) => Some((foe, Why::Messenger)),
        Some((who, None)) => Some((who, Why::Summoned)),
        None => others
            .find(|one| one.monster && one.race == TROGLODYTE && one.against_player)
            .map(|one| (one.foe, Why::People)),
    }
}

/// None leaves an ordinary mage's turn. A shaman must be seen. No such
/// condition holds for another troglodyte or for its enemy.
pub(super) fn visits(scene: &mut impl Scene, who: CharacterId) -> Option<Result<Procedure, Gone>> {
    let world = scene.world();
    if world.opponent(who).is_some() || world.character(who)?.is_shape() {
        return None;
    }
    let shaman = person(scene, who, Wanted::read(b"shaman"), People::Here);
    let priest = shaman.map(|one| (one, world.opponent(one)));
    let others = world.people(world.room_of(who)?).filter_map(|other| {
        let foe = world.opponent(other)?;
        let is = world.character(other)?;
        Some(Clash {
            monster: is.kind() != Kind::Player,
            race: is.traits().race,
            against_player: world.character(foe)?.kind() == Kind::Player,
            foe,
        })
    });
    if let Some((foe, why)) = protects(priest, others) {
        let words = match why {
            Why::Summoned => "$n growls 'How dare you summon me!'",
            Why::Messenger => "$n screams 'You dare touch my holy messenger!? DIE!'",
            Why::People => "$n growls 'Death to those attacking my people!'",
        };
        scene.act(&Act::new(words, who), To::Room);
        return Some(
            scene
                .strikes(who, foe, Blow::Plain)
                .map(Procedure::Everything),
        );
    }
    if scene.random().number(0, 5) != 0 {
        return None;
    }
    let words = "$n slowly fades into ethereal emptiness.";
    scene.act(&Act::new(words, who), To::Room);
    let gone = leaving::leaves(scene, Leaver::Monster(who));
    debug_assert!(gone.is_ok(), "an idle monster may leave");
    Some(scene.world().still_there(who).map(Procedure::Everything))
}

#[cfg(kani)]
mod proofs {
    use super::*;
    #[kani::proof]
    #[kani::unwind(5)]
    fn first_animal_the_cook_can_see() {
        let guests: [Guest; 3] = kani::any();
        let wanted = for_the_pot(guests.into_iter().enumerate());
        let meal = |g: Guest| {
            let species = g.race == 8 || g.race == 11 || g.race == 14;
            species && g.visible && !g.player
        };
        for i in 0..3 {
            if meal(guests[i]) {
                assert!(wanted.is_some_and(|j| j <= i));
            }
        }
        if let Some(i) = wanted {
            assert!(meal(guests[i]));
        }
        kani::cover!(
            wanted == Some(1)
                && guests[0].race == 13
                && guests[0].visible
                && !guests[0].player
                && meal(guests[2])
        );
        kani::cover!(
            wanted == Some(2)
                && guests[0].race == 8
                && guests[0].player
                && guests[1].race == 11
                && !guests[1].visible
                && guests[2].race == 14
        );
        kani::cover!(wanted.is_none());
    }

    #[kani::proof]
    #[kani::unwind(5)]
    fn the_priest_first_then_the_first_ally_in_a_fight() {
        let shaman: Option<(u8, Option<u8>)> = kani::any();
        let others = [0u8, 1, 2].map(|foe| Clash {
            monster: kani::any(),
            race: kani::any(),
            against_player: kani::any(),
            foe,
        });
        let result = protects(shaman, others.into_iter());
        let attacks = |i: usize| {
            let one = others[i];
            one.monster && one.race == 37 && one.against_player
        };
        match shaman {
            Some((who, enemy)) => {
                let why = if enemy.is_some() {
                    Why::Messenger
                } else {
                    Why::Summoned
                };
                assert!(result == Some((enemy.unwrap_or(who), why)));
            }
            None => {
                for i in 0..3 {
                    if attacks(i) {
                        assert!(result.is_some_and(|(foe, _)| usize::from(foe) <= i));
                    }
                }
                if let Some((foe, why)) = result {
                    assert!(why == Why::People && attacks(usize::from(foe)));
                }
            }
        }
        kani::cover!(matches!(result, Some((_, Why::Summoned))) && attacks(0));
        kani::cover!(matches!(result, Some((_, Why::Messenger))) && attacks(0));
        kani::cover!(result == Some((1, Why::People)) && attacks(2));
        kani::cover!(result.is_none() && others[0].race == 37 && others[0].monster);
    }

    #[kani::proof]
    #[kani::unwind(5)]
    fn a_single_visible_player_above_twenty_suffices() {
        let guests: [Guest; 3] = kani::any();
        let wanted = needs_help(guests.into_iter());
        let mut best = 0;
        for g in guests {
            if g.visible && g.player {
                best = best.max(g.level);
            }
        }
        assert_eq!(wanted, best >= 21);
        kani::cover!(
            wanted
                && best == 21
                && guests[2].player
                && guests[2].visible
                && !guests[0].player
                && !guests[1].visible
        );
        kani::cover!(
            !wanted
                && best == 20
                && guests[1].level > 20
                && !guests[1].visible
                && guests[2].level > 20
                && !guests[2].player
        );
    }
}
