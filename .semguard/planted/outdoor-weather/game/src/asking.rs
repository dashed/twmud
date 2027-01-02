mod looks_outside {
    use super::*;
    use crate::world::live::World;

    fn weather(world: &World, who: CharacterId, report: Report) -> bool { //~ outdoor-weather
        let _ = report.condition();
        world.room_of(who).is_some()
    }

    fn terrain(world: &World, who: CharacterId) -> &'static str { //~ outdoor-weather
        if world.outdoors(who) { "field" } else { "inside" }
    }
}

mod always_rain {
    use super::*;
    use crate::world::live::World;

    fn weather(world: &World, who: CharacterId) -> bool { //~ outdoor-weather
        world.outdoors(who)
    }
}
