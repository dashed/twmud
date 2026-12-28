fn planted_disaster(game: &mut (impl crate::fight::WithoutKiller + crate::movement::Arrives), what: crate::calendar::hour::Disaster) {
    let _ = what.number();
    crate::disasters::strike(game, what); //~ weather-in-its-hour
}
