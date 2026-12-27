//! Who the hunter seeks, as the marks come and go in the same scene.
use conformance::spells::{self, Door, Event, Person, Place, Turns};
use conformance::steps;
use game::class::Class;
use game::world::flags::DoorFlags;
use game::world::number::{Direction, ItemNumber, MonsterNumber};
use rules::position::Position;
use serde_json::{Value, json};

pub(super) fn serve() {
    let path = std::env::var_os("SPELLS").expect("SPELLS is not set");
    let player = |level, place, kills| {
        let mut p = Person {
            place,
            kills,
            ..spells::somebody()
        };
        p.is_also(Class::Warrior, level);
        p
    };
    // Sleeping keeps the warrior spells out. The bounty procedure
    // itself runs before mobile_activity checks for sleep.
    let hunter = Person {
        position: Position::Sleeping,
        is_away: true,
        ..player(20, Place::Here, false).into_monster()
    };
    let mut scene = spells::in_a_field(vec![
        hunter,
        player(20, Place::Near, true),
        player(10, Place::Near, false),
        player(50, Place::Here, false),
        player(1, Place::Here, false),
    ]);
    scene.doors = vec![Door {
        from: Place::Here,
        way: Direction::East,
        to: Place::Near.room(),
        names: "gate",
        flags: DoorFlags::CLOSED,
        key: ItemNumber::NONE,
    }];
    let mut both = Turns::new(&scene, spells::start(path.as_ref()));
    let mut marked = [false; 4];
    let mut state = Value::Null;
    steps::serve(|request| {
        let (answer, served) = if let Some((action, _)) = request {
            let sought = both.sought(0).unwrap_or(0);
            let change = match action {
                "charge_first" if !marked[1] && sought != 1 => Some(1),
                "charge_second" if !marked[2] && sought != 2 => Some(2),
                "change_here" => Some(3),
                "pardon" if marked[sought] => Some(sought),
                "charge_first" | "charge_second" | "pardon" => return (false, state.clone()),
                "turn" => None,
                other => panic!("no such action: {other}"),
            };
            if let Some(person) = change {
                both.marked(person, !marked[person]);
                ("Mark", false)
            } else {
                let (seen, served) = both.acts(0, MonsterNumber(12011), 1);
                let read = |part: &str| {
                    seen.events
                        .iter()
                        .any(|e| matches!(e,Event::Reads{who:4,text} if text.contains(part)))
                };
                let struck = seen.events.iter().any(|e| {
                    matches!(
                        e,
                        Event::Struck {
                            by: 0,
                            who: 3,
                            with: -1
                        }
                    )
                });
                assert_eq!(struck, read("Murder! Scum of the earth!"));
                let answer = if struck {
                    "Strike"
                } else if read("spits in disgust.") {
                    "Disgust"
                } else if read("gets a determined look") {
                    "Search"
                } else {
                    "Wait"
                };
                (answer, served)
            }
        } else {
            both.reset();
            ("Ready", false)
        };
        let sought = both.sought(0).unwrap_or(0);
        let [first, second, local] = both.marks([1, 2, 3]);
        marked = [false, first, second, local];
        state = json!({"first":first,"second":second,"local":local,
                     "sought":sought,"answer":answer,"served":served});
        (true, state.clone())
    });
}
