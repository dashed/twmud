//! A fight, in the server's own fight.c (`drive/combat.c`), and with typed commands on a whole
//! server (`combat/played.rs`).

mod corpse;
mod gone;
mod loot;
mod played;
mod shapes;
mod shields;

use std::path::PathBuf;
use std::sync::OnceLock;

use conformance::combat::number::{
    ACT_ISNPC, HOLD, ITEM_ARMOR, ITEM_NODROP, ITEM_TRASH, ITEM_WEAPON, MAX_WEAR, SKILL_DUAL_WIELD,
    TYPE_HIT, TYPE_UNDEFINED, WEAR_BODY, WEAR_HEAD, WIELD,
};
use conformance::combat::{Answer, Event, Server, Who};
use conformance::compile::{Build, driver};
use rules::flags::Immunities;
use rules::position::Position;

/// Memory that is not the server's own any more ends it.
fn program() -> &'static PathBuf {
    static PROGRAM: OnceLock<PathBuf> = OnceLock::new();
    PROGRAM.get_or_init(|| driver("combat", Build::Sanitize))
}

// ---- What patch 0122 mended ----------------------------------------------------------------

const EAST: i64 = 1;
const WEST: i64 = 3;

/// Two archers, 0 and 1, in a room, and in the room east of it two monsters, 2 and 3, that see
/// them and survive an arrow.
fn two_archers() -> Server {
    let mut server = Server::new(program());
    for request in ["room 0 0", "room 0 0", "exit 0 1 1 0", "exit 1 3 0 0"] {
        server.set(request);
    }
    for who in 0..4 {
        server.set(format_args!("character {}", who / 2));
        if who >= 2 {
            server.set(format_args!("be {who} body {ACT_ISNPC}"));
            server.set(format_args!("be {who} hit 500"));
            server.set(format_args!("be {who} max_hit 500"));
            server.set(format_args!("be {who} sees {}", WEST + 1));
        }
    }
    server
}

/// Whoever is shot at misses nothing: they charge the archer, whether or not the arrow hits.
fn shoot(server: &mut Server, archer: usize, monster: usize) -> Answer {
    let seen = server.does("see").seen;
    server.set(format_args!("item {ITEM_WEAPON} 0 1 4 12 0 1 1"));
    let arrow = seen.items.len();
    server.does(format_args!("shot {archer} {monster} {arrow} {EAST} 1"))
}

#[test]
fn a_monster_charges_the_last_who_shot_at_it() {
    let mut server = two_archers();
    assert_eq!(shoot(&mut server, 0, 2).seen.charging, [Some(2)]);
    let both = shoot(&mut server, 1, 2).seen;
    assert_eq!(both.charging, [Some(2)]);
    assert_eq!(both.body(2).charges, Some(1));

    // East twice leads back to the same room. The monster sees its own arrow come back,
    // but it still charges the archer.
    server.set("exit 1 1 0 0");
    server.set("exit 0 3 1 0");
    server.set("be 2 sees -1");
    server.set(format_args!("be 2 immune {}", Immunities::PIERCE.0));
    server.set(format_args!("item {ITEM_WEAPON} 0 1 4 12 0 1 1"));
    let arrow = both.items.len();
    let back = server.does(format_args!("shot 2 2 {arrow} {EAST} 2"));
    let roars = |event: &Event| matches!(event, Event::Act { text, .. } if text.contains("roars"));
    assert!(back.events.iter().any(roars));
    assert_eq!(back.seen.charging, [Some(2)]);
    assert_eq!(back.seen.body(2).charges, Some(1));

    // The archer is in the other room: nothing is in the way, but nobody moves here.
    let round = server.does("round");
    assert_eq!(round.parts("hunt"), [[2, 1]]);
    assert_eq!(round.seen.charging, []);
    assert_eq!(round.seen.body(2).charges, None);
}

#[test]
fn who_is_gone_is_not_charged_and_does_not_charge() {
    // The one who charges leaves before the round; and on the way, as when what they meet kills
    // them, with another one behind them in the list.
    let mut server = two_archers();
    shoot(&mut server, 0, 2);
    shoot(&mut server, 0, 3);
    assert_eq!(server.does("leave 3").seen.charging, [Some(2)]);
    assert_eq!(server.does("round").parts("hunt"), [[2, 0]]);

    for (gone, hunted) in [(3, vec![[2, 0]]), (2, vec![[3, 0]]), (0, vec![])] {
        let mut server = two_archers();
        shoot(&mut server, 0, 2);
        assert_eq!(shoot(&mut server, 0, 3).seen.charging, [Some(3), Some(2)]);
        // The events of a round are: may 3 go, 3 goes, and so on.
        server.set("be 3 clear 1");
        server.set(format_args!("then 1 gone {gone}"));
        let round = server.does("round");
        assert_eq!(round.parts("move"), [[3, WEST + 1]]);
        assert_eq!(round.parts("hunt"), hunted, "{gone} goes");
        assert_eq!(round.seen.charging, []);
    }

    // The one who is charged leaves before the round.
    let mut server = two_archers();
    shoot(&mut server, 0, 2);
    let gone = server.does("leave 0").seen;
    assert_eq!(gone.charging, []);
    assert_eq!(gone.body(2).charges, None);
}

#[test]
fn who_leaves_as_one_charges_is_in_no_charge() {
    // The monster roars, and a program that hears it ends the archer, or the monster itself.
    let roars = |event: &Event| matches!(event, Event::Act { text, .. } if text.contains("roars"));
    let usual = shoot(&mut two_archers(), 0, 2);
    assert_eq!(usual.seen.charging, [Some(2)]);
    let roar = usual.events.iter().position(roars).expect("a roar");
    for gone in [0, 2] {
        let mut server = two_archers();
        server.set(format_args!("item {ITEM_WEAPON} 0 1 4 12 0 1 1"));
        server.set(format_args!("then {roar} gone {gone}"));
        let shot = server.does(format_args!("shot 0 2 0 {EAST} 1"));
        assert!(shot.seen.characters[gone].is_none());
        assert_eq!(shot.seen.charging, [], "{gone} goes");
        assert_eq!(
            server.does("round").parts("hunt"),
            <[[i64; 2]; 0]>::default()
        );
    }
}

/// At a certain hit, give just one of the two immunity to piercing.
#[test]
fn whose_immunity_counts_for_a_missile() {
    for (immune, comes) in [
        (0, " narrowly misses you!"),
        (2, "$p from the west hits you!"),
    ] {
        let mut server = two_archers();
        // They would hit anybody.
        server.set("be 0 to_hit 100");
        server.set(format_args!("be {immune} immune {}", Immunities::PIERCE.0));
        let events = shoot(&mut server, 0, 2).events;
        let reads =
            |event: &Event| matches!(event, Event::Act { text, .. } if text.contains(comes));
        assert!(events.iter().any(reads), "{immune} is immune: {events:?}");
    }
}

// ---- What patch 0123 mended ----------------------------------------------------------------

/// The draw for what a player takes from a player whom they have killed.
fn slot_drawn(event: &Event) -> Option<(i64, i64)> {
    match event {
        // The one for the slot is the only one of its bounds.
        Event::Drew(how, [0, to], slot) if how == "number" && (18..=19).contains(to) => {
            Some((*to, *slot))
        }
        _ => None,
    }
}

/// A player, 0, kills another, 1, who wears a thing on the body, 0, and one on the head, 1, which
/// may be cursed, and carries a third, 2. `slots` are drawn for what is taken.
fn kill_and_loot(cursed: bool, slots: [i64; 2]) -> Answer {
    let mut server = Server::new(program());
    server.set("room 0 0");
    server.set("character 0");
    server.set("character 0");
    server.set("be 1 hit 1");
    let extra = if cursed { ITEM_NODROP } else { 0 };
    for extra in [0, extra, 0] {
        server.set(format_args!("item {ITEM_ARMOR} 0 0 0 0 {extra} 10 1"));
    }
    server.set(format_args!("wear 0 1 {WEAR_BODY}"));
    server.set(format_args!("wear 1 1 {WEAR_HEAD}"));
    server.set("carry 2 1");
    // What is drawn before it: tired, the wound and the shields, the announcement and the cry.
    let before = "0 ".repeat(13);
    server.set(format_args!("choices {before} {} {}", slots[0], slots[1]));
    let killed = server.does(format_args!("damage 0 1 60 {TYPE_HIT}"));
    assert_eq!(killed.answer, 1, "1 is dead");
    let drawn: Vec<_> = killed.events.iter().filter_map(slot_drawn).collect();
    assert_eq!(drawn.len(), 2, "{killed:?}");
    assert_eq!(
        drawn[0].1, slots[0],
        "the first draw is where the test takes it to be"
    );
    killed
}

#[test]
fn a_killer_takes_what_the_victim_wears() {
    let killed = kill_and_loot(false, [WEAR_BODY, WEAR_HEAD]).seen;
    assert_eq!(killed.body(0).carried, [1, 0]);
    // What is left is in the corpse.
    let corpse = killed.thing(2).within;
    assert_eq!(
        killed.thing(corpse.expect("a corpse")).short,
        "the corpse of Body1"
    );
}

#[test]
fn a_killer_draws_among_the_slots_there_are() {
    let killed = kill_and_loot(false, [0, MAX_WEAR - 1]);
    let drawn: Vec<_> = killed.events.iter().filter_map(slot_drawn).collect();
    assert_eq!(drawn, [(MAX_WEAR - 1, 0), (MAX_WEAR - 1, MAX_WEAR - 1)]);
    assert!(killed.seen.body(0).carried.is_empty());
}

#[test]
fn a_killer_does_not_get_what_is_cursed() {
    let killed = kill_and_loot(true, [WEAR_HEAD, WEAR_BODY]).seen;
    assert_eq!(killed.body(0).carried, [0]);
    // It has one place.
    let cursed = killed.thing(1);
    assert_eq!((cursed.by, cursed.on, cursed.room), (None, None, None));
    let corpse = killed.thing(cursed.within.expect("a corpse"));
    assert!(corpse.items.contains(&1) && !corpse.items.contains(&0));
}

// ---- What patch 0177 mended ----------------------------------------------------------------

/// Who does something to whom.
type Act = (Option<Who>, Option<Who>);

/// A monster, 0, kills another, 1, and tears a piece off: who does what to whom after the death,
/// and how many things lie there then. If `leaves`, the program of 0 for this ends 0.
fn kill_and_tear_off(leaves: bool) -> (Vec<Act>, usize) {
    let play = |set: &[String]| {
        let mut server = Server::new(program());
        server.set("room 0 0");
        for who in 0..2 {
            server.set("character 0");
            server.set(format_args!("be {who} body {ACT_ISNPC}"));
        }
        server.set("be 1 hit 1");
        set.iter().for_each(|request| server.set(request));
        server.does(format_args!("damage 0 1 60 {TYPE_HIT}"))
    };
    let is = |event: &Event, name: &str| matches!(event, Event::Part(part, _) if part == name);
    let usual = play(&[]).events;
    let program = usual.iter().position(|event| is(event, "kill2")).unwrap();
    let mut drawn = usual.iter().filter_map(|event| match event {
        Event::Drew(_, bounds, _) => Some(*bounds),
        _ => None,
    });
    // 19 and 20 are for a piece, and 0 is the first of them.
    let before = drawn.position(|bounds| bounds == [1, 20]).unwrap();
    let mut set = vec![format!("choices {} 19 0", "0 ".repeat(before))];
    if leaves {
        set.push(format!("then {program} gone 0"));
    }
    let killed = play(&set);
    let after = killed.events.iter().skip_while(|event| !is(event, "kill2"));
    let acts = after.filter_map(|event| match event {
        Event::Act { actor, other, .. } => Some((*actor, *other)),
        _ => None,
    });
    (acts.collect(), killed.seen.rooms[0].items.len())
}

#[test]
fn a_killer_who_has_left_is_not_taken_for_the_dead() {
    let (dies, cries) = ((Some(1), None), (Some(1), None));
    let tears = (Some(0), Some(1));
    // A piece and the corpse.
    assert_eq!(
        kill_and_tear_off(false),
        (vec![cries, dies, tears, tears, cries], 2)
    );
    assert_eq!(kill_and_tear_off(true), (vec![cries, dies, cries], 2));
}

/// A player, 0, kills another, 1, and leaves the game as they do. What 1 wore is in the corpse, as
/// after any other death, and nobody draws for it.
#[test]
fn a_killer_who_has_left_takes_nothing() {
    let play = |leaves: Option<usize>| {
        let mut server = Server::new(program());
        server.set("room 0 0");
        server.set("character 0");
        server.set("character 0");
        server.set("be 1 hit 1");
        for (item, slot) in [WEAR_BODY, WEAR_HEAD].into_iter().enumerate() {
            server.set(format_args!("item {ITEM_ARMOR} 0 0 0 0 0 10 1"));
            server.set(format_args!("wear {item} 1 {slot}"));
        }
        if let Some(event) = leaves {
            server.set(format_args!("then {event} gone 0"));
        }
        server.does(format_args!("damage 0 1 60 {TYPE_HIT}"))
    };
    let usual = play(None).events;
    assert_eq!(usual.iter().filter_map(slot_drawn).count(), 2);
    let is_program = |event: &Event| matches!(event, Event::Part(part, _) if part == "kill2");
    let killed = play(usual.iter().position(is_program));
    assert!(killed.seen.characters[0].is_none());
    assert_eq!(killed.events.iter().filter_map(slot_drawn).count(), 0);
    let corpse = killed.seen.thing(0).within.expect("a corpse");
    assert_eq!(killed.seen.thing(corpse).items.len(), 2);
    assert!(killed.seen.thing(corpse).items.contains(&1));
}

// ---- What patch 0124 mended ----------------------------------------------------------------

/// Whatever cannot be rented falls to the ground, in the order in which it was carried.
#[test]
fn many_things_that_cannot_be_rented_fall() {
    for count in [1, 30, 31, 100] {
        let mut server = Server::new(program());
        server.set("room 0 0");
        server.set("character 0");
        server.set(format_args!("be 0 body {ACT_ISNPC}"));
        for what in 0..=count {
            let rent = if what == 0 { 10 } else { -1 };
            server.set(format_args!("item {ITEM_TRASH} 0 0 1 0 0 {rent} 1"));
            server.set(format_args!("carry {what} 0"));
        }
        let dead = server.does("die 0").seen;
        assert_eq!(dead.characters, [None]);
        // The newest is first where it is carried and where it lies.
        let fell = dead.rooms[0]
            .items
            .iter()
            .filter(|what| (1..=count).contains(*what));
        assert!(fell.eq((1..=count).collect::<Vec<_>>().iter()), "{count}");
        let kept = dead.thing(0).within.expect("a corpse");
        assert_eq!(dead.thing(kept).items, [0]);
    }
}

// ---- What patch 0139 mended ----------------------------------------------------------------

/// A slatherer grows back while it does not fight, the more the worse it is: up to a fifth of what it
/// can have. A blow may have left it with exactly 0, and then it lies there stunned and does the same.
#[test]
fn a_slatherer_grows_back_from_nothing() {
    const MOST: i64 = 100;
    let mut server = Server::new(program());
    for had in -5..=MOST {
        for request in ["new", "room 0 0", "character 0", "be 0 body 8"] {
            server.set(request);
        }
        server.set(format_args!("be 0 max_hit {MOST}"));
        server.set(format_args!("be 0 hit {had}"));
        let after = server.does("regenerate 0");
        let grows = match had {
            ..0 => 5,
            0 => MOST / 5,
            _ => (MOST / had).clamp(5, MOST / 5),
        };
        let has = (had + grows).min(MOST);
        let now = after.seen.body(0);
        assert_eq!(now.hit, has, "from {had}");
        let position = match has {
            0 => Position::Stunned,
            _ => Position::Standing,
        };
        assert_eq!(now.position, i64::from(position as i8), "from {had}");
    }
}

/// Somebody has a sword, 0, in the main hand, and a dagger without sides, 1, in the other one.
#[test]
fn the_weapon_that_struck_snaps() {
    for (kind, snaps) in [(SKILL_DUAL_WIELD, Some(1)), (TYPE_UNDEFINED, None)] {
        let mut server = Server::new(program());
        for request in ["room 0 0", "character 0", "character 0"] {
            server.set(request);
        }
        server.set("be 0 to_hit 1000");
        server.set("be 1 hit 1000");
        server.set(format_args!("item {ITEM_WEAPON} 0 2 6 3 0 0 1"));
        server.set(format_args!("item {ITEM_WEAPON} 0 0 0 3 0 0 1"));
        server.set(format_args!("wear 0 0 {WIELD}"));
        server.set(format_args!("wear 1 0 {HOLD}"));
        // It hits, and as weakly as it can.
        server.set(format_args!("choices{}", " 0".repeat(20)));
        let blow = server.does(format_args!("blow 0 1 {kind}"));
        let broken: Vec<_> = blow.parts("scrap").iter().map(|scrap| scrap[1]).collect();
        assert_eq!(broken, Vec::from_iter(snaps));
        // What is left of the one that snaps does next to nothing.
        assert_eq!(blow.seen.body(1).hit < 1000, snaps.is_none());
        let held = &blow.seen.body(0).worn;
        assert_eq!(held[WIELD as usize], Some(0));
        assert_eq!(held[HOLD as usize], (snaps != Some(1)).then_some(1));
    }
}

/// A player, 0, and a monster, 1. These have a weapon in the main hand that has so many sides: the
/// first one of them has item 0.
fn two_with_weapons(armed: &[usize], sides: i64) -> Server {
    let mut server = Server::new(program());
    for request in ["room 0 0", "character 0", "character 0"] {
        server.set(request);
    }
    server.set(format_args!("be 1 body {ACT_ISNPC}"));
    for who in 0..2 {
        server.set(format_args!("be {who} hit 1000"));
    }
    for (item, who) in armed.iter().enumerate() {
        server.set(format_args!("item {ITEM_WEAPON} 0 2 {sides} 3 0 0 1"));
        server.set(format_args!("wear {item} {who} {WIELD}"));
    }
    server
}

/// `consider` asks ten times what the weapons of both would do. That is no blow.
#[test]
fn to_consider_somebody_breaks_no_weapon() {
    for sides in [0, 6] {
        let considered = two_with_weapons(&[0, 1], sides).does("consider 0 1");
        assert_eq!(considered.parts("scrap"), Vec::<&[i64]>::new());
        for who in 0..2 {
            let worn = &considered.seen.body(who).worn;
            assert_eq!(worn[WIELD as usize], Some(who), "{sides}");
        }
        // Dice without sides are not thrown.
        let draws = considered.events.iter();
        let draws = draws.filter(|event| matches!(event, Event::Drew(..)));
        assert_eq!(draws.count(), if sides == 0 { 0 } else { 20 });
    }
}

/// In these places of skills.c somebody strikes besides the usual blows: with what they thrust, or
/// back at somebody who did not stun them. The weapon that struck breaks there too, and no other.
#[test]
fn a_skill_breaks_the_weapon_that_struck() {
    const THRUST: i64 = 151;
    const STUN: i64 = 154;
    const PINCH: i64 = 346;
    // The skill, what is read where somebody strikes, and who does.
    let places = [
        (THRUST, "$n returns the attack!", 1),
        (THRUST, "$n takes a wild lunge, but $N absorbs the blow!", 0),
        (THRUST, "$n takes a wild lunge at $N!", 0),
        (PINCH, "$n fails to stun $N with a nerve pinch!", 1),
        (STUN, "$n fails to stun $N!", 1),
    ];
    let mut came = [0; 5];
    for skill in [THRUST, PINCH, STUN] {
        for choice in (0..100).step_by(3) {
            // Nobody pinches with a weapon in their hand.
            let armed: &[usize] = if skill == PINCH { &[1] } else { &[0, 1] };
            let mut server = two_with_weapons(armed, 0);
            // Whoever is a monster needs no class for a skill.
            server.set(format_args!("be 0 body {ACT_ISNPC}"));
            server.set(format_args!("be 0 skill_{skill} 50"));
            let choices = format!(" {choice}").repeat(40);
            server.set(format_args!("choices{choices}"));
            let done = server.does(format_args!("skill 0 1 {skill}"));
            let read = |what: &str| {
                let mut all = done.events.iter();
                all.any(|event| matches!(event, Event::Act { text, .. } if text == what))
            };
            let place = places
                .iter()
                .position(|(of, text, _)| *of == skill && read(text));
            let broken = done.parts("scrap");
            let Some(place) = place else {
                assert!(broken.is_empty(), "{skill} {choice}: nobody struck");
                continue;
            };
            came[place] += 1;
            let who = places[place].2;
            let item = armed.iter().position(|one| *one == who).unwrap();
            assert_eq!(broken, [[who as i64, item as i64]], "{skill} {choice}");
        }
    }
    assert!(!came.contains(&0), "{came:?}");
}
