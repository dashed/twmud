#[test]
fn an_aura_does_the_same_as_in_the_server() {
    use conformance::spells::{At, Event, Next, Place, Thing};
    use game::class::Class;
    use game::skills::Skill;
    use game::world::number::ItemNumber;

    use crate::spells::{in_a_field, rig, somebody};
    let mut server = rig();
    let mut one = somebody();
    one.is_also(Class::Paladin, 60);
    one.knows = vec![(Skill::Aura, 100)];
    let mut scene = in_a_field(vec![one]);
    let (active, _) = scene.server_reads(&mut server, "aura ice", 4);
    let ice = active
        .events
        .iter()
        .any(|e| matches!(e, Event::Reads { who: 0, text } if text.contains("create an ice aura")));
    assert!(ice, "{:?}", active.events);
    let floor = At::OnTheFloor(Place::Here);
    scene.things = vec![
        Thing::new(floor, ItemNumber::NONE),
        Thing::new(floor, ItemNumber(15)),
    ];
    let all = [Next::Types("aura decompose".to_owned()), Next::Pulses(20)];
    let theirs = scene.server_goes_on(&mut server, &all, 4);
    assert_eq!(theirs[1].things.len(), 1);
    assert_eq!(theirs[1].things[0].number, -1);
}
