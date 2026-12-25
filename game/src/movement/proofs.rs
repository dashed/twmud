//! What must be true of whoever goes from one room to the next, whatever they, their mount, the door
//! and the two rooms are like. Only Kani compiles this: see conformance/prove.sh.

use super::*;
use crate::world::code::Code;

fn any_walker() -> Walker {
    Walker {
        player: kani::any(),
        immortal: kani::any(),
        god: kani::any(),
        lord: kani::any(),
        brujah: kani::any(),
        stealthy: kani::any(),
        huge: kani::any(),
        liquid: kani::any(),
        roams: kani::any(),
        hunting: kani::any(),
        charmed: kani::any(),
        flies: kani::any(),
        breathes_water: kani::any(),
        sneaks: kani::any(),
        has_boat: kani::any(),
        has_lift: kani::any(),
        moves: kani::any(),
        // Nothing here looks at the others.
        ..Walker::default()
    }
}

fn any_ground() -> Ground {
    let sector: usize = kani::any();
    Ground {
        sector: Sector::ALL.get(sector).copied(),
        zone: ZoneNumber(kani::any()),
        indoors: kani::any(),
        deadly: kani::any(),
        for_gods: kani::any(),
        for_lords: kani::any(),
        for_brujah: kani::any(),
        tunnel: kani::any(),
        no_sneaking: kani::any(),
    }
}

fn any_door() -> Door {
    Door {
        named: kani::any(),
        closed: kani::any(),
        secret: kani::any(),
    }
}

/// Who pays has the points, so nobody goes below 0; and nothing costs more than what is liquid pays
/// under water.
#[kani::proof]
fn nobody_goes_farther_than_they_can() {
    let (walker, mount) = (any_walker(), any_walker());
    let mount = kani::any::<bool>().then_some(&mount);
    if let Ok(points) = toll(&walker, mount, &any_ground(), &any_ground()) {
        let left = mount.unwrap_or(&walker).moves - points;
        assert!(0 < points && points <= 20 * 15 && left >= 0);
        kani::cover!(points == 20 * 15, "the dearest");
        kani::cover!(left == 0, "the last point");
        kani::cover!(mount.is_some() && walker.moves == 0, "the mount pays");
    }
}

/// No mortal is in water, in the air or in the sky without what it takes there, neither to come nor
/// to go.
#[kani::proof]
fn no_mortal_drowns_or_falls() {
    let (walker, mount) = (any_walker(), any_walker());
    let mount = kani::any::<bool>().then_some(&mount);
    let (from, to) = (any_ground(), any_ground());
    kani::assume(!walker.immortal && toll(&walker, mount, &from, &to).is_ok());
    let is_in = |sector| from.sector == Some(sector) || to.sector == Some(sector);
    let carrier = mount.unwrap_or(&walker);
    let both_breathe = walker.breathes_water && carrier.breathes_water;
    if is_in(Sector::Underwater) {
        assert!(both_breathe);
    }
    if is_in(Sector::WaterNoSwim) {
        assert!(carrier.flies || both_breathe || (mount.is_none() && walker.has_boat));
    }
    if is_in(Sector::Air) {
        assert!(carrier.flies);
    }
    if is_in(Sector::Sky) {
        assert!(walker.has_lift || walker.sneaks);
    }
    kani::cover!(
        is_in(Sector::Underwater) && mount.is_some(),
        "a mount with gills"
    );
    kani::cover!(
        is_in(Sector::WaterNoSwim) && !both_breathe && !carrier.flies,
        "a boat"
    );
    kani::cover!(
        is_in(Sector::Air) && is_in(Sector::Sky),
        "from the air into the sky"
    );
}

/// To gods the ground is nothing, but it tires them.
#[kani::proof]
fn a_god_is_only_ever_too_tired() {
    let (walker, mount) = (any_walker(), any_walker());
    let mount = kani::any::<bool>().then_some(&mount);
    kani::assume(walker.immortal);
    if let Err(why) = toll(&walker, mount, &any_ground(), &any_ground()) {
        assert!(matches!(
            why,
            Refusal::Exhausted | Refusal::MountIsExhausted
        ));
        kani::cover!(why == Refusal::Exhausted, "on foot");
        kani::cover!(why == Refusal::MountIsExhausted, "on a mount");
    }
}

/// A closed door stops everybody but two: a god who is stealthy, and what is liquid where the door is
/// no secret. However somebody comes in, there is room for them, for their mount and for their size.
#[kani::proof]
fn a_door_lets_in_whom_it_should() {
    let (walker, mounted) = (any_walker(), kani::any());
    let (door, from, to) = (any_door(), any_ground(), any_ground());
    let crowd: usize = kani::any();
    let passes = may_pass(&walker, mounted, door, &from, &to, crowd);
    match passes {
        Ok(Passage::Open) => assert!(!door.closed),
        Ok(Passage::ThroughTheDoor) => {
            assert!(door.closed && door.named && walker.stealthy && walker.immortal);
        }
        Ok(Passage::ThroughTheCracks) => {
            assert!(door.closed && door.named && walker.liquid && !door.secret);
        }
        // Nobody learns of a door that they cannot know of.
        Err(Refusal::Closed) => assert!(door.closed && door.named && !door.secret),
        Err(_) => {}
    }
    if passes.is_ok() {
        assert!(!to.indoors || !(mounted || walker.huge));
        assert!(!to.deadly || !mounted);
        if let (Some(most), false) = (to.tunnel, walker.immortal) {
            assert!(crowd <= usize::from(most));
            kani::cover!(door.closed, "through a closed door into a tunnel");
        }
    }
    kani::cover!(passes == Ok(Passage::Open), "open");
    kani::cover!(passes == Ok(Passage::ThroughTheDoor), "through the door");
    kani::cover!(
        passes == Ok(Passage::ThroughTheCracks),
        "through the cracks"
    );
    kani::cover!(passes == Err(Refusal::Closed), "closed");
    kani::cover!(passes == Err(Refusal::OutOfZone), "out of the zone");
}

/// Nothing stops a player on their own feet who is not huge from going into a room for everybody.
#[kani::proof]
fn a_player_is_not_stopped_without_a_reason() {
    let (walker, door) = (any_walker(), any_door());
    let (from, to) = (any_ground(), any_ground());
    kani::assume(walker.player && !walker.huge && !door.closed);
    kani::assume(!to.for_gods && !to.for_lords && !to.for_brujah && to.tunnel.is_none());
    let passes = may_pass(&walker, false, door, &from, &to, kani::any());
    assert!(passes == Ok(Passage::Open));
    kani::cover!(from.zone != to.zone, "into another zone");
}

/// A room says whom it is for, and nobody else walks into it, through any door.
#[kani::proof]
fn the_rooms_of_gods_are_for_gods() {
    let (walker, door, to) = (any_walker(), any_door(), any_ground());
    let crowd = kani::any();
    let passes = may_pass(&walker, kani::any(), door, &any_ground(), &to, crowd);
    // Magic asks only the second of the two.
    assert!(passes.is_err() || to.keeps_out(&walker, crowd).is_none());
    if to.keeps_out(&walker, crowd).is_none() {
        assert!(!to.for_gods || walker.god);
        assert!(!to.for_lords || walker.lord);
        assert!(!to.for_brujah || walker.brujah);
        assert!(!to.indoors || !walker.huge);
    }
    if passes.is_ok() {
        kani::cover!(to.for_gods && door.closed, "a god, through a door");
        kani::cover!(to.for_lords && door.closed, "a lord, through a door");
        kani::cover!(to.for_brujah && door.closed, "a brother, through a door");
    }
}
