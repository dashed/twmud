
mod map_names {
    use crate::world::code::{Named, Sector};

    fn room(sector: Sector) -> &'static str { //~ outdoor-weather
        sector.name()
    }
}

mod public_names {
    use crate::world::code::Sector;

    fn room(sector: Option<Sector>) -> Option<&'static str> {
        Some(sector?.terrain())
    }
}
