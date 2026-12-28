//! Boundaries outside the walk with two purchases.

use conformance::hero::training::{BLACK, BLUE, Classroom, MENTAT, RED, hears, ring};
use conformance::scratch_for_process;
use conformance::telling::Event;
use game::world::flags::{ItemFlags, MonsterFlags, RoomFlags};
use std::path::Path;

pub(super) fn other_lessons() {
    let dir = scratch_for_process("other-lessons");
    prices_and_replies(&dir);
    what_is_learned(&dir);
    requests(&dir);
    last_entry(&dir);
}

fn prices_and_replies(dir: &Path) {
    let mut room = Classroom::new(5_000_000, 899_999);
    room.add(500, "ruby", 12, 0, "A\n13 20\n", 11);
    let mut here = room.school(super::program(), dir);
    here.bring(0, &ring(BLUE, 1));
    here.bring(0, &ring(BLACK, 2));
    assert!(!here.visit(MENTAT, 0, 72, "blue").1);
    assert!(!here.visit(MENTAT, 0, 72, "blue Ben").1);
    assert!(hears(
        &here.visit(MENTAT, 0, 72, "red teacher21").0,
        "Give what?"
    ));
    assert!(hears(
        &here.visit(MENTAT, 0, 72, "blue teacher20").0,
        "HP dming"
    ));
    here.check_request(19);
    assert!(hears(
        &here.visit(MENTAT, 0, 72, "blue teacher21").0,
        "can't afford"
    ));
    assert_eq!(here.inventory(0), [ring(BLUE, 1), ring(BLACK, 2)]);
    let result = here.result(0);
    assert_eq!(&result[..3], &[5_000_000, 899_999, 50]);
    let mut red = ring(RED, 3);
    red.flags = ItemFlags::NODROP.0;
    here.bring(0, &red);
    assert!(hears(
        &here.visit(MENTAT, 0, 72, "red teacher21").0,
        "CURSED"
    ));
    here.bring(1, &red);
    assert!(here.visit(MENTAT, 1, 72, "red teacher21").1);
    here.bring(22, &red);
    assert!(hears(
        &here.visit(MENTAT, 22, 72, "red teacher21").0,
        "Go away mutt!"
    ));
    here.visit(MENTAT, 1, 59, "");
    here.result(0);
}

fn what_is_learned(dir: &Path) {
    let mut room = Classroom::new(168_000_000, 7_200_000);
    // A sleeping master does not answer by himself. Another who is
    // awake can still hand him the offer. Dexterity already exceeds 18.
    room.scene.land.characters[21].position = 4;
    room.scene.land.characters[0]
        .own
        .as_mut()
        .unwrap()
        .numbers
        .dexterity = 19;
    room.add(
        500,
        "ruby",
        12,
        0,
        "A\n1 2\nA\n3 1\nA\n4 1\nA\n2 1\nA\n5 1\n",
        11,
    );
    room.add(501, "potion", 10, 103, "", 11);
    room.add(2231, "life", 4, 103, "", 400);
    room.add(8513, "plenty", 3, 103, "", 100);
    let mut here = room.school(super::program(), dir);
    assert!(!here.visit(21, 0, 59, "").1);
    for teacher in [22, 22, 23, 24, 25, 26] {
        here.bring(0, &ring(500, teacher));
        let words = here
            .visit(MENTAT, 0, 72, &format!("ruby teacher{teacher}"))
            .0;
        assert!(hears(&words, "turns to dust."));
        here.check_request(teacher as usize - 1);
        here.result(0);
    }
    for (number, word, kind, teacher) in [
        (501, "potion", 10, 27),
        (2231, "life", 4, 27),
        (8513, "plenty", 3, 28),
    ] {
        let mut wand = ring(number, number);
        wand.kind = kind;
        wand.values[3] = 103;
        here.bring(0, &wand);
        let words = here
            .visit(MENTAT, 0, 72, &format!("{word} teacher{teacher}"))
            .0;
        assert_eq!(hears(&words, "turns to dust."), kind != 10);
        here.check_request(teacher - 1);
        here.result(0);
    }
    let final_numbers = here.result(0);
    assert_eq!(
        &final_numbers[..13],
        &[0, 0, 50, 100, 18, 10, 18, 18, 18, 18, 0, -1, -1]
    );
    assert_eq!(here.inventory(0).len(), 1);
}

fn requests(dir: &Path) {
    let room = Classroom::new(0, 0);
    let mut here = room.school(super::program(), dir);
    let mut asks = 0;
    for _ in 0..64 {
        let (words, took) = here.visit(MENTAT, 0, 0, "");
        assert_eq!(hears(&words, "I need "), took);
        if took {
            asks += 1;
            here.visit(MENTAT, 1, 59, "");
        }
    }
    assert!(asks >= 4);
    here.result(0);
    // The first choice precedes the test for silence, but no roll
    // follows it. A master with nothing to choose reports that once.
    let mut room = Classroom::new(0, 0);
    room.scene.land.rooms[0].flags = RoomFlags::SILENCE.0;
    let mut here = room.school(super::program(), dir);
    assert!(!here.visit(MENTAT, 0, 0, "").1);
    here.result(0);
    for expected in [1, 0] {
        let (words, _) = here.visit(27, 1, 59, "");
        assert_eq!(
            words.iter().filter(|e| matches!(e, Event::Log(_))).count(),
            expected
        );
    }
    here.result(0);
}

fn last_entry(dir: &Path) {
    let mut room = Classroom::new(5_000_000, 900_000);
    // As in the shipped world, the first teacher has no assignment.
    room.scene.land.characters[19].body &= !MonsterFlags::SPEC.0.cast_signed();
    // Three entries are already there, two for the same red ring.
    for number in 1000..=1027 {
        room.add(number, &format!("ring{number}"), 12, 0, "A\n12 20\n", 11);
    }
    let mut here = room.school(super::program(), dir);
    let (words, _) = here.visit(MENTAT, 0, 59, "");
    assert!(hears(&words, "ring1026") && !hears(&words, "ring1027"));
    assert_eq!(
        words.iter().filter(|e| matches!(e, Event::Log(_))).count(),
        1
    );
    here.bring(0, &ring(1027, 1));
    // The listener must leave a gift to an ordinary monster to the give command.
    assert!(!here.visit(MENTAT, 0, 72, "ring1027 teacher20").1);
    assert_eq!(here.inventory(0), [ring(1027, 1)]);
    assert!(hears(
        &here.visit(MENTAT, 0, 72, "ring1027 teacher21").0,
        "useless"
    ));
    here.bring(0, &ring(1026, 2));
    assert!(hears(
        &here.visit(MENTAT, 0, 72, "ring1026 teacher21").0,
        "turns to dust."
    ));
    let result = here.result(0);
    assert_eq!(&result[..3], &[0, 0, 54]);
}
