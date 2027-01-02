
mod map_names {
    use crate::world::code::{Named, Sector};

    fn room(sector: Sector, report: crate::calendar::weather::Report) -> &'static str { //~ outdoor-weather
        let _ = report.condition();
        sector.name()
    }
}

mod public_names {
    use crate::world::code::Sector;

    fn room(sector: Option<Sector>) -> Option<&'static str> { //~ outdoor-weather
        Some(sector?.terrain())
    }
}

mod current_weather {
    use crate::world::code::Sector;

    fn room(sector: Sector, report: crate::calendar::weather::Report) -> (&'static str, &'static str) {
        (sector.terrain(), report.condition().name)
    }
}
