#[test]
fn an_aura_does_the_same_as_in_the_server() {
    use conformance::spells::Event;
    use game::class::Class;
    use game::skills::Skill;

    use crate::spells::{in_a_field, rig, somebody};
    let mut server = rig();
    let mut one = somebody();
    one.is_also(Class::Paladin, 60);
    one.knows = vec![(Skill::Aura, 100)];
    let scene = in_a_field(vec![one]);
    let (active, _) = scene.server_reads(&mut server, "aura ice", 4);
    let ice = active
        .events
        .iter()
        .any(|e| matches!(e, Event::Reads { who: 0, text } if text.contains("create an ice aura")));
    assert!(ice, "{:?}", active.events);
}
