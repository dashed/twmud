//! One wraith in both games. Which number comes up may vary. Drive the
//! choice with the first seed that gives that choice on every possible
//! range for this walk. Only the result and the draw count are observed.

use conformance::spells::{self, At, Event, Person, Place, Thing, Turns};
use conformance::steps;
use conformance::world::Seeded;
use game::class::Class;
use game::random::Random;
use game::world::number::{ItemNumber, MonsterNumber};
use serde_json::{Value, json};

pub(super) fn serve() {
    let path = std::env::var_os("SPELLS").expect("SPELLS is not set");
    let other = spells::somebody;
    let mut wraith = other();
    wraith.is_also(Class::Warrior, 75);
    let hunter = Person {
        is_away: true,
        ..wraith.into_monster()
    };
    let mut room = spells::in_a_field(vec![hunter, other(), other()]);
    // The latest one in the world comes first.
    room.things = vec![
        Thing::new(At::Carried(1), ItemNumber(1105)),
        Thing::new(At::OnTheFloor(Place::Here), ItemNumber(1105)),
    ];
    let mut turns = None;
    let mut now = Value::Null;
    let mut asked = 0u8;
    let mut loose = true;
    let mut taken = false;
    steps::serve(|request| {
        let Some((action, _)) = request else {
            // The C++ estimate persists across different scenes. A world
            // therefore gets a fresh driver process.
            turns = Some(Turns::new(&room, spells::start(path.as_ref())));
            loose = true;
            taken = false;
            asked = 0;
            now = json!({"loose":loose,"taken":taken,"asked":asked,"deed":"Ready","drew":false,"served":false});
            return (true, now.clone());
        };
        let choosing = !taken && asked == 0;
        let rings = 1 + i32::from(loose);
        let wants = match action {
            "misses" if choosing => Some(rings + 1),
            "takes" if choosing && loose => Some(1),
            "asks" if choosing => Some(rings),
            "destroys" if taken => None,
            "warns" if asked == 1 => None,
            "strikes" if asked == 2 => None,
            "asks" | "takes" | "misses" | "destroys" | "warns" | "strikes" => {
                return (false, now.clone());
            }
            other => panic!("no such turn {other}"),
        };
        let seed = wants.map_or(0, |wanted| {
            (0..256)
                .find(|seed| (rings + 1..=4).all(|n| Seeded::new(*seed).number(1, n) == wanted))
                .expect("a seed for the choice")
        });
        let (seen, served) = turns.as_mut().unwrap().acts(0, MonsterNumber(2), seed);
        assert!(seen.drawn <= 1);
        assert_eq!(seen.things[0].at, [-1, 1]);
        let before = taken;
        let extra = seen.things.get(1);
        loose = extra.is_some_and(|thing| thing.at == [-2, 1]);
        taken = extra.is_some_and(|thing| thing.at == [-1, 0]);
        assert_eq!(usize::from(loose || taken) + 1, seen.things.len());
        let hears = |words: &str| {
            seen.events
                .iter()
                .any(|e| matches!(e,Event::Reads{who:1,text} if text.contains(words)))
        };
        let deed = if seen.events.iter().any(|e| {
            matches!(
                e,
                Event::Struck {
                    by: 0,
                    who: 1,
                    with: -1
                }
            )
        }) {
            "Hit"
        } else if hears("give me The Ring *NOW*") {
            asked = 2;
            "Warned"
        } else if hears("give me The Ring") {
            asked = 1;
            "Asked"
        } else if taken && hears("gets the Ring.") {
            "PickedUp"
        } else if before && !taken && hears("grimaces happily.") {
            "Destroyed"
        } else {
            "Missed"
        };
        now = json!({"loose":loose,"taken":taken,"asked":asked,"deed":deed,"drew":seen.drawn==1,"served":served});
        (true, now.clone())
    });
}
