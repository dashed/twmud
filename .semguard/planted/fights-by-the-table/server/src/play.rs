fn planted_fight(play: &mut Play<'_, CharacterId>, who: CharacterId, whom: CharacterId) {
    game::spells::working::Magic::attacks(play, who, whom); //~ fights-by-the-table
}
