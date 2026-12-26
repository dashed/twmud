//! The vials of druids in skills.c.
use conformance::spells::{At, Kinds, Thing};
use game::class::Class;
use game::skills::Skill;
use game::world::number::ItemNumber;

use crate::spells::{in_a_field, rig, somebody};

#[test]
fn a_druid_brews_the_same_as_in_the_server() {
    let mut server = rig();
    let mut druid = somebody();
    druid.is_also(Class::Druid, 100);
    druid.knows = vec![(Skill::Brew, 101)];
    let mut scene = in_a_field(vec![druid]);
    for (name, number, label) in [
        ("fireshield", 8731, "an orange"),
        ("poisonshield", 8725, "a black"),
        ("moveshield", 8727, "a green"),
        ("fly", 8722, "a grey"),
    ] {
        scene.things = vec![Thing::new(At::Carried(0), ItemNumber(number))];
        let (seen, _) = scene.server_reads(&mut server, &format!("brew {name}"), 4);
        let [item] = &seen.things[..] else {
            panic!("{name}")
        };
        assert_eq!(item.number, 6649);
        assert_eq!(item.texts[1], format!("{label} vial marked by druids"));
        if name == "fireshield" {
            assert!(item.texts[2].contains("beautiful orange vial"));
        }
    }

    scene.kinds = Kinds::None;
    for number in [ItemNumber::NONE, ItemNumber(8718)] {
        scene.things = vec![Thing::new(At::Carried(0), number)];
        let (seen, _) = scene.server_reads(&mut server, "brew healing", 4);
        assert_eq!(seen.things.len(), 1);
        assert_eq!(seen.things[0].number, i64::from(number.0));
        assert_eq!((seen.people[0].mana, seen.people[0].waits), (100, 0));
    }
}
