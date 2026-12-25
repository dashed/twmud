//! What `game::effects` has as tables, entry by entry against the server's own functions
//! (`drive/effects.c`).

use conformance::effects::Server;
use conformance::effects::rust::{Step, Worn, somebody, world};
use conformance::places::blank;
use conformance::session::login;
use game::effects::change::{Change, Flags};
use game::effects::numbers::Numbers;
use game::effects::{Besides, Effects, race, texts, worn};
use game::world::code::Coded;
use game::world::flags::{AffectFlags, MoreAffectFlags};
use game::world::live::{Causes, Money, Newcomer, OwnFlags, Player, Things};
use game::world::number::ItemNumber;

use super::steps::program;

/// `MAX_SKILLS` in spells.h.
const SKILLS: usize = 490;

#[test]
fn each_race_has_its_flags() {
    let mut server = Server::new(program());
    let mut some = 0;
    let lines = server.lines("races");
    assert_eq!(lines.len(), 129);
    for (line, race) in lines.iter().zip(-1..) {
        let Flags { affected, more, .. } = race::flags(race);
        assert_eq!(*line, format!("{race} {} {}", affected.0, more.0));
        some += usize::from(race::flags(race) != Flags::default());
    }
    assert_eq!(some, 19);
}

/// The race alone says which flags a player has of their own, also when it is another one by now. A
/// monster has those of its record, whatever its race is.
#[test]
fn own_flags_follow_the_race_of_a_player() {
    let mut world = world();
    let of_record = Flags::affected(AffectFlags::SNEAK);
    for own_flags in [OwnFlags::OfRace, OwnFlags::OfRecord(of_record)] {
        let mut who = Newcomer {
            causes: Causes::new(Numbers::default(), own_flags, Effects::default()),
            ..somebody(&mut world)
        };
        for race in -1..=127 {
            who.traits.race = race;
            let id = world.enter_player(login("Somebody"), who, Player::default());
            let flags = match own_flags {
                OwnFlags::OfRace => race::flags(race),
                OwnFlags::OfRecord(flags) => flags,
            };
            assert_eq!(world.flags_of(id), Some(flags), "{race}");
            let things = Things::Go;
            who = world
                .extract_character(id, things)
                .unwrap()
                .0
                .with(Money::default());
        }
    }
}

#[test]
fn each_end_is_read() {
    let mut server = Server::new(program());
    let hex = |text: &str| -> String { text.bytes().map(|b| format!("{b:02x}")).collect() };
    let lines = server.lines("messages");
    assert_eq!(lines.len(), SKILLS);
    for (line, of) in lines.iter().zip(0..) {
        let text = texts::text(of).map_or("none".to_owned(), hex);
        assert_eq!(*line, format!("{of} {text}"));
    }
}

/// What a piece of armor is worth at each place of the body, and that nothing else is armor.
#[test]
fn armor_counts_where_it_is_worn() {
    let mut server = Server::new(program());
    let own = server.ask("player 0").as_numbers();
    let mut counting = 0;
    for place in 0..=18 {
        for kind in 0..=30 {
            for value in [-3, 0, 7] {
                let step = Step::Wear(
                    place,
                    Worn {
                        kind,
                        value,
                        changes: vec![(0, 0)],
                    },
                );
                let theirs = server.ask(&step.to_string()).as_numbers();
                let mut item = blank(ItemNumber(0));
                item.kind = Coded::from_number(kind);
                item.values[0] = value;
                // A weapon can make a monster stronger, so that they can hold it, but no player.
                let ours = own.changed(&worn::worn(&item, place));
                assert_eq!(ours, theirs, "{step:?}");
                counting += usize::from(ours != own);
                server.ask(&format!("take {place}"));
            }
        }
    }
    // Two values at seven places.
    assert_eq!(counting, 14);
}

/// Each flag that there can be, given by an item and an effect: whoever goes first leaves it to the
/// other, and the last takes it along. If something takes it away before, it stays away.
#[test]
fn each_flag_has_its_givers() {
    let mut server = Server::new(program());
    let word = |on: i8| {
        (0..64).map(move |bit| Change {
            on,
            by: 1 << bit,
            flags: 0,
        })
    };
    let kinds = |on: i8| word(on).take(32);
    let mut all: Vec<Change> = word(29).chain(word(48)).collect();
    all.extend([26, 27, 28].into_iter().flat_map(kinds));
    for change in all {
        let given = change.flags();
        assert_ne!(given, Flags::default(), "{change:?}");
        for effect_first in [true, false] {
            let mut effects = Effects::default();
            server.ask("player 0");
            server.ask(&format!("wear 0 11 0 1 {} {}", change.on, change.by));
            let ours = effects.begin(conformance::effects::rust::lasting(3, change));
            let theirs = server.ask(&format!("effect 3 5 {} {} 0 0 0 0 0", change.by, change.on));
            let mut worn = vec![change];
            let seen = |effects: &Effects, worn: &[Change]| {
                effects.flags(Besides {
                    own: Flags::default(),
                    worn,
                })
            };
            assert_eq!(seen(&effects, &worn), given);
            assert_eq!(theirs.as_flags(), given, "{change:?}");
            for end in [effect_first, !effect_first] {
                let theirs = match end {
                    true => {
                        assert!(effects.end(ours));
                        server.ask("end 0")
                    }
                    false => {
                        worn.clear();
                        server.ask("take 0")
                    }
                };
                assert_eq!(theirs.as_flags(), seen(&effects, &worn), "{change:?}");
            }
            assert_eq!(seen(&effects, &worn), Flags::default());
        }
    }
}

/// A flag that a skill has set stays when an effect that gave it too is over. The C++ server does
/// not know who set it, and takes it away: FIXES.md, "Only in the Rust server".
#[test]
fn what_a_skill_set_stays() {
    let mut server = Server::new(program());
    let hides = Change {
        flags: AffectFlags::HIDE.0 as i64,
        ..Change::default()
    };
    server.ask("player 0");
    server.ask(
        Step::On(AffectFlags::HIDE.0, 0)
            .to_string()
            .lines()
            .next()
            .unwrap(),
    );
    server.ask(&format!("effect 166 5 0 0 {} 0 0 0 0", hides.flags));
    assert_eq!(server.ask("end 0").as_flags(), Flags::default());

    let mut effects = Effects::default();
    effects.set(Flags::affected(AffectFlags::HIDE));
    let id = effects.begin(conformance::effects::rust::lasting(166, hides));
    assert!(effects.end(id));
    let alone = Besides {
        own: Flags::default(),
        worn: &[],
    };
    assert_eq!(effects.flags(alone), hides.flags());
    // Whatever takes it away takes it for good.
    effects.clear(Flags::affected(AffectFlags::HIDE).with(Flags::more(MoreAffectFlags(u64::MAX))));
    assert_eq!(effects.flags(alone), Flags::default());
}
