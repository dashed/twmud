//! Following the same elf through many turns. Only the hour and
//! reaching the end of a trip are supplied by the walk.
use conformance::spells::{self, Person, Turns};
use conformance::steps;
use game::class::Class;
use game::world::flags::DoorFlags;
use game::world::number::{Direction, MonsterNumber, RoomNumber};
use serde_json::{Value, json};

pub(super) fn serve() {
    let path = std::env::var_os("SPELLS").expect("SPELLS is not set");
    let mut elf = spells::somebody();
    elf.is_also(Class::Warrior, 10);
    let elf = Person {
        is_away: true,
        ..elf.into_monster()
    };
    let scene = spells::in_a_field(vec![elf, spells::somebody()]);
    let mut both = Turns::new(&scene, spells::start(path.as_ref()));
    let mut state = Value::Null;
    steps::serve(|request| {
        let served = if let Some((action, _)) = request {
            match action {
                "arrive" => {
                    let (_, _, Some(to)) = both.delivery(0) else {
                        return (false, state.clone());
                    };
                    both.arrives(0, to);
                    false
                }
                "morning" | "night" => {
                    both.hour(if action == "morning" { 7 } else { 22 });
                    both.acts(0, MonsterNumber(1495), 4).1
                }
                other => panic!("no such action: {other}"),
            }
        } else {
            both.reset();
            both.arrives(0, RoomNumber(1414));
            for (here, to) in [(1414, 3009), (3009, 3030), (3030, 1499), (1499, 1414)] {
                both.exit(
                    RoomNumber(here),
                    Direction::East,
                    RoomNumber(to),
                    DoorFlags::CLOSED,
                );
            }
            false
        };
        let (job, site, trail) = both.delivery(0);
        state = json!({"job":format!("{job:?}"),"site":site.0,"trail":trail.map_or(0,|to|to.0),"served":served});
        (true, state.clone())
    });
}
