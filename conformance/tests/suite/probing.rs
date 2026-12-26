use conformance::spells::{Event, Next, Seen};
use game::class::Class;
use game::skills::Skill;
use game::world::flags::MonsterFlags;

use crate::spells::{in_a_field, rig, somebody};

fn reads(seen: &Seen, reader: i64, part: &str) -> bool {
    seen.events.iter().any(|event| {
        matches!(event, Event::Reads { who, text } if *who == reader && text.contains(part))
    })
}

#[test]
fn two_psis_probe_as_in_the_server() {
    let mut server = rig();
    let mut psi = somebody();
    psi.is_also(Class::Psionicist, 15);
    psi.knows = vec![(Skill::Probe, 90)];
    psi.mana = 30;
    let mut other = psi.clone();
    other.is_also(Class::Psionicist, 115);
    other.mana = 45;
    let mut target = somebody();
    target.is_also(Class::Warrior, 15);
    target.nature = MonsterFlags::WIMPY;
    target.experience = 3_000_000_001;
    psi.hit_points = 300_000_000;
    let field = in_a_field(vec![psi, other, target.into_monster()]);
    let start = Next::Types("probe person2".into());
    let join = Next::AlsoTypes(1, "probe".into());
    // The second draw is 100. Only the joiner pays, and can try again at once.
    let retry = [start.clone(), join.clone(), join.clone(), Next::Pulses(1)];
    let seen = field.server_goes_on(&mut server, &retry, 88);
    assert!(reads(&seen[2], 0, "A lot less than you."));
    assert!(reads(&seen[2], 1, "3000000001"));
    assert!(reads(&seen[2], 1, "Default"));
}
