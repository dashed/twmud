use super::*;

/// Each number may be anything in the requested interval. A fifth draw or a draw
/// from the other generator is already a mistake.
#[derive(Default)]
struct Draws {
    hits: [(i32, i32, i32); 4],
    count: usize,
}

impl Random for Draws {
    fn number(&mut self, from: i32, to: i32) -> i32 {
        assert!(from <= to);
        let got: i32 = kani::any();
        kani::assume(got >= from && got <= to);
        self.hits[self.count] = (from, to, got);
        self.count += 1;
        got
    }

    fn number_range(&mut self, _: i32, _: i32) -> i32 {
        unreachable!("no draw from the other generator")
    }
}

#[kani::proof]
fn only_the_exposed_pay_and_the_storm_draws_each_cost() {
    let what: Disaster = kani::any();
    let on: Exposed = kani::any();
    let mut random = Draws::default();
    let got = impact(what, on, &mut random);
    let [first, one, two, three] = random.hits;
    assert!(first.0 == 1 && first.1 == 1000);
    let strikes = match what {
        Disaster::Earthquake => 419,
        Disaster::Volcano => 75,
        Disaster::LightningStorm => 745,
        Disaster::Tornado => 549,
        Disaster::DarkCloud => 727,
    };
    let reached = first.2 == strikes && on.outdoors && on.connected;
    let spared = reached && on.level < 16;
    let suffers = reached && !spared && !on.immortal;
    assert!((got == Impact::Miss) == !(spared || suffers));
    assert!((got == Impact::Spared) == spared);
    kani::cover!(spared && on.immortal, "even a young god reads the rescue");
    kani::cover!(suffers && on.level == 16, "the first level at risk");
    if !suffers {
        assert!(random.count == 1);
        return;
    }
    let draw = |d: (i32, i32, i32), low, high| {
        assert!(d.0 == low && d.1 == high);
        d.2
    };
    let wanted = match what {
        Disaster::Earthquake => Impact::Quake(draw(one, 10, 45)),
        Disaster::Volcano => Impact::Lava(draw(one, 50, 200)),
        Disaster::LightningStorm => Impact::Lightning {
            hit: draw(one, 50, 150),
            mana: draw(two, 50, 150),
            moves: draw(three, 50, 150),
        },
        Disaster::Tornado => Impact::Wind(draw(one, 50, 200)),
        Disaster::DarkCloud => Impact::Cloud(draw(one, 100, 300)),
    };
    let storm = what == Disaster::LightningStorm;
    assert!(random.count == if storm { 4 } else { 2 });
    assert!(got == wanted);
    kani::cover!(
        storm && one.2 != two.2 && one.2 != three.2 && two.2 != three.2,
        "three different costs"
    );
}

#[kani::proof]
#[kani::should_panic]
fn sparing_a_sixteenth_level_hero_is_noticed() {
    let mut random = Draws::default();
    let on = Exposed {
        connected: true,
        outdoors: true,
        level: 16,
        immortal: false,
    };
    let got = impact(Disaster::DarkCloud, on, &mut random);
    kani::assume(random.hits[0].2 == 727);
    kani::cover!(matches!(got, Impact::Cloud(_)), "first unprotected level");
    assert!(got == Impact::Spared);
}
