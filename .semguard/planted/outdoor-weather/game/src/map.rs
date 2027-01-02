
mod sector_as_shelter {
    use super::*;

    fn shown(sector: Sector) -> bool { //~ outdoor-weather
        sector != Sector::Inside
    }
}
