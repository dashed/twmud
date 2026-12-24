//! The tables that a blow reads, entry by entry.

use conformance::combat::Event;
use conformance::combat::number::{ACT_ISNPC, AFF_DODGE};
use game::fight::{backstabs, damage_of_strength, dodges};
use game::skills::Skill;

use super::{ON_LAND, server, two_people};

#[test]
fn strength_and_backstabs_count_as_in_the_server() {
    let answer = server().does("tables");
    for (table, entries, ours) in [
        ("strength", 31, damage_of_strength as fn(u8) -> i32),
        ("backstab", 255, backstabs),
    ] {
        let theirs = answer.parts(table);
        assert_eq!(theirs.len(), entries);
        for (at, entry) in (0..=u8::MAX).zip(theirs) {
            let here = [i64::from(at), i64::from(ours(at))];
            assert_eq!(entry, here, "{table} {at}");
        }
    }
}

/// Every dexterity with 21 grades of the skill, or with the spell, against somebody who is better by up
/// to 12 levels. The number of the chance itself still dodges, and the next does not. In six of these
/// cases a `double` would give another number than the `float` of the server.
#[test]
fn everybody_dodges_as_often_as_in_the_server() {
    let dodge = Skill::Dodge.number();
    let mut server = server();
    let mut dodges_with = |dexterity: u8, learned: Option<u8>, above: i32, percent: i64| {
        two_people(&mut server, ON_LAND);
        for who in 0..2 {
            server.set(format_args!("be {who} body {ACT_ISNPC}"));
        }
        server.set(format_args!("be 0 level_2 {}", 20 + above));
        server.set("be 1 level_2 20");
        server.set(format_args!("be 1 dexterity {dexterity}"));
        match learned {
            Some(learned) => server.set(format_args!("be 1 skill_{dodge} {learned}")),
            None => server.set(format_args!("be 1 affected {AFF_DODGE}")),
        }
        // The lowest number that can be drawn is 0 here.
        server.set(format_args!("choices {}", percent - 1));
        let answer = server.does("blow 0 1 -1");
        let is_out =
            |event: &Event| matches!(event, Event::Act { text, .. } if text.contains("You dodge"));
        answer.events.iter().any(is_out)
    };
    for dexterity in 1..=25 {
        for learned in (0..=100).step_by(5).map(Some).chain([None]) {
            let above = (i32::from(dexterity) + i32::from(learned.unwrap_or(0))) % 14 - 1;
            let chance = dodges(dexterity, learned, above);
            let case = format!("{chance}%: {dexterity}, {learned:?}, {above}");
            if chance > 0 {
                assert!(
                    dodges_with(dexterity, learned, above, chance.into()),
                    "{case}"
                );
            }
            let next = i64::from(chance.max(0)) + 1;
            assert!(!dodges_with(dexterity, learned, above, next), "{case}");
        }
    }
}
