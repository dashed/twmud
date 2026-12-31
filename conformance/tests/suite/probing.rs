//! One psi starts a probe and another can join it. Compare each step with skills.c, including
//! the wait on the first psi and the monster when either of them goes elsewhere.

use conformance::spells::{At, Event, Next, Person, Place, Scene, Seen, Thing};
use ephyra::Source;
use game::class::Class;
use game::skills::Skill;
use game::world::flags::{AffectFlags, MonsterFlags, MoreAffectFlags, PlayerFlags};
use game::world::number::ItemNumber;

use crate::spells::{in_a_field, rig, somebody};
use crate::{cover, reaches};

fn psi(g: &mut Source) -> Person {
    let mut psi = somebody();
    psi.is_also(
        Class::Psionicist,
        *g.pick(&[
            15, 19, 20, 29, 30, 39, 40, 49, 50, 74, 75, 99, 100, 114, 115,
        ]),
    );
    psi.knows = vec![(Skill::Probe, *g.pick(&[1, 60, 90]))];
    psi.mana = *g.pick(&[30, 45, 100]);
    psi.sees_colors = g.bool();
    psi.hit_points = *g.pick(&[10, 30, 60, 100, 150, 500]);
    if g.bool() {
        psi.chosen = PlayerFlags::CONTINUOUS;
    }
    psi
}

fn scene(g: &mut Source, trained: bool) -> (Scene, Vec<Next>, u64) {
    let mut monster = somebody();
    monster.is_also(Class::Psionicist, *g.pick(&[15, 20, 125]));
    let mut monster = monster.into_monster();
    monster.takes_up(Class::Psionicist);
    monster.knows = vec![(Skill::Probe, 80)];
    monster.hit_points = *g.pick(&[10, 60, 100, 800]);
    monster.most.hit_points = 1_000;
    monster.saving_throws = [-3, 0, 1, 10, 12];
    monster.abilities = [11, 12, 13, 14, 15];
    monster.experience = 50_000_000;
    monster.gold = 71;
    monster.alignment = -530;
    if g.bool() {
        monster.nature = MonsterFlags::WIMPY;
    }
    if g.bool() {
        monster.affected = AffectFlags::FLYING;
    }
    if g.bool() {
        monster.more = MoreAffectFlags::TOLERANCE;
    }

    let mut scene = in_a_field(vec![psi(g), psi(g), monster]);
    // On the second visit, use two skilled psionicists. The first is
    // experienced enough to read even immunities after a successful join.
    let first = if trained {
        for who in &mut scene.people[..2] {
            who.is_also(Class::Psionicist, 115);
            who.knows = vec![(Skill::Probe, 90)];
        }
        "probe person2"
    } else {
        *g.weighted(&[
            (9, "probe person2"),
            (3, "probe the PERSON2 now"),
            (2, "probe"),
            (2, "probe person1"),
            (2, "probe nobody"),
        ])
    };
    let mut steps = vec![Next::Types(first.to_owned())];
    let choice = g.int(0..8);
    if choice != 0 && g.bool() {
        let thing = Thing::new(At::Carried(2), ItemNumber(3042));
        scene.things = vec![thing.clone(), thing];
    }
    match choice {
        0 => steps.push(Next::Dies(2)),
        1 => steps.push(Next::GoesTo(0, Place::Near)),
        2 => steps.push(Next::GoesTo(2, Place::Far)),
        3 => steps.push(Next::Types("probe".to_owned())),
        4 => steps.push(Next::AlsoTypes(2, "probe".to_owned())),
        5 => {
            steps.push(Next::GoesTo(0, Place::Near));
            steps.push(Next::GoesTo(0, Place::Here));
        }
        _ => {}
    }
    steps.push(Next::Pulses(g.int(1..=4)));
    // A joiner names nobody, or somebody else altogether. Either way the first choice holds.
    let second = *g.pick(&["probe", "probe person0", "probe nobody"]);
    steps.push(Next::AlsoTypes(1, second.to_owned()));
    (scene, steps, g.int(0..u64::MAX))
}

fn reads(seen: &Seen, reader: i64, part: &str) -> bool {
    seen.events.iter().any(|event| {
        matches!(event, Event::Reads { who, text } if *who == reader && text.contains(part))
    })
}

#[test]
fn two_psis_probe_as_in_the_server() {
    const TEXTS: [&str; 11] = [
        "Syntax is: probe",
        "You can't use probe on other players",
        "You can't find",
        "You're currently using probe",
        "You try to probe",
        "Waiting for another psi",
        "Default",
        "Won't run!",
        "Carrying:",
        "Saving Throws:",
        "Susceptible to:",
    ];
    let outcomes = [
        &TEXTS[..],
        &["moves", "dies", "leaves", "both pay", "target waits"],
    ]
    .concat();
    let mut server = rig();

    // Eleven psis enter another room before the next pulse. The ten newest there and
    // whoever joins probe the last arrival's monster. Only the oldest keeps waiting.
    let mut one = somebody();
    one.is_also(Class::Psionicist, 60);
    one.knows = vec![(Skill::Probe, 90)];
    let mut many = vec![one; 12];
    many[11].place = Place::Near;
    let mut stays = somebody();
    stays.is_also(Class::Warrior, 15);
    many.extend([stays.clone().into_monster(), stays.into_monster()]);
    let crowd = in_a_field(many);
    let mut meeting = Vec::new();
    for who in 0..11 {
        let target = if who == 10 { 13 } else { 12 };
        meeting.push(Next::AlsoTypes(who, format!("probe person{target}")));
        meeting.push(Next::GoesTo(who, Place::Near));
    }
    meeting.push(Next::AlsoTypes(11, "probe person12".into()));
    meeting.push(Next::Pulses(1));
    let seen = crowd.server_goes_on(&mut server, &meeting, 0);
    assert_eq!(crowd.ours_goes_on(&meeting, 0), seen);
    let joined = &seen[11];
    assert_eq!(joined.probes, [(0, 12)]);
    assert_eq!(joined.people[0].mana, 100);
    for who in 1..=11 {
        assert!(reads(joined, who as i64, "Probing person13:"));
        assert_eq!(joined.people[who].mana, 40);
    }
    assert!(seen[12].probes.is_empty());

    let field = conformance::spells::Probe::field();
    let start = Next::Types("probe person2".into());
    let join = Next::AlsoTypes(1, "probe".into());
    // The second draw is 100. Only the joiner pays, and can try again at once.
    let retry = [start.clone(), join.clone(), join.clone(), Next::Pulses(1)];
    let seen = field.server_goes_on(&mut server, &retry, 88);
    assert_eq!(field.ours_goes_on(&retry, 88), seen);
    assert_eq!(seen[1].probes, [(0, 2)]);
    assert!(reads(&seen[1], 1, "You try to probe person2"));
    for who in 0..2 {
        let then = &seen[1].people[who];
        assert_eq!((then.mana, then.waits), (30, 0));
        let done = &seen[2].people[who];
        assert_eq!((done.mana, done.waits), (-30, 24));
    }
    assert!(seen[2].probes.is_empty());
    assert!(reads(&seen[2], 0, "A lot less than you."));
    assert!(reads(&seen[2], 1, "3000000001"));
    assert!(reads(&seen[2], 1, "Default"));
    assert!(seen[3].probes.is_empty());

    // They go away and return between two pulses. Only the original room holds the wait.
    for change in [Next::Rezone, Next::Rebuild] {
        let rebuilt = change == Next::Rebuild;
        let history = [
            start.clone(),
            Next::GoesTo(0, Place::Near),
            Next::GoesTo(1, Place::Near),
            Next::GoesTo(2, Place::Near),
            change,
            Next::GoesTo(0, Place::Here),
            Next::GoesTo(1, Place::Here),
            Next::GoesTo(2, Place::Here),
            Next::Pulses(1),
            join.clone(),
        ];
        let seen = field.server_goes_on(&mut server, &history, 0);
        assert_eq!(field.ours_goes_on(&history, 0), seen, "{history:?}");
        assert_eq!(seen[1].probes.is_empty(), rebuilt);
        assert_eq!(reads(&seen[2], 1, "Syntax is: probe"), rebuilt);
    }

    let visits = |g: &mut Source| [scene(g, false), scene(g, true)];
    reaches(&outcomes, 1_200, visits, |both| {
        for (scene, steps, seed) in both {
            let theirs = scene.server_goes_on(&mut server, &steps, seed);
            let ours = scene.ours_goes_on(&steps, seed);
            assert_eq!(ours, theirs, "{steps:?}");
            for text in TEXTS {
                cover(theirs.iter().any(|seen| reads(seen, 0, text)), text);
            }
            let began = theirs[0].probes == [(0, 2)];
            if began {
                assert_eq!(theirs[0].people[0].mana, i64::from(scene.people[0].mana));
            }
            let last = theirs.last().unwrap();
            let both = reads(last, 1, "Probing person2:");
            if both {
                assert!(reads(last, 0, "Probing person2:"));
                assert!(last.probes.is_empty());
                for who in 0..2 {
                    let mana = i64::from(scene.people[who].mana);
                    assert_eq!(last.people[who].mana, mana - 60);
                }
            }
            cover(both, "both pay");
            cover(
                both && last.people[2].room == Some(Place::Far.room().0),
                "moves",
            );
            cover(began && last.people[2].room.is_none(), "dies");
            cover(
                began && last.people[0].room == Some(Place::Near.room().0),
                "leaves",
            );
            let target = theirs
                .iter()
                .any(|seen| reads(seen, 2, "currently using probe"));
            cover(target, "target waits");
        }
    });
    conformance::inventory::behavior::shows_behaviors(
        "probing::two_psis_probe_as_in_the_server",
        &[conformance::inventory::behavior::Observation::paired(
            "timer",
            "probe",
            "probing::two_psis_probe_as_in_the_server",
            "timer:probe",
            "skill:probe",
            "probe_states_matched",
            "probe_states_matched",
        )],
    );
}
