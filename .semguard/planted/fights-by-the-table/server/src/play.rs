fn planted_fight(play: &mut Play<'_, CharacterId>, who: CharacterId, whom: CharacterId) {
    game::spells::working::Magic::attacks(play, who, whom); //~ fights-by-the-table
    let _ = game::fight::FeelsAura::feels_aura(play, who, whom, 1, game::skills::Aura::Fire); //~ fights-by-the-table
}
