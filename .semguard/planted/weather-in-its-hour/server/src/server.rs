fn planted_pirate(play: &mut Play<'_>, what: game::calendar::hour::AtPier) {
    game::pirates::happens(play, what); //~ weather-in-its-hour
}
