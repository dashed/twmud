impl Play<'_> {
    fn planted_forgets_all(&mut self, who: CharacterId) {
        let _ = self.game.world.extract_character(who, Things::Go); //~ what-goes-together
    }
    fn planted_forgets_the_fight(&mut self, who: CharacterId) {
        following::part(self, who);
        let _ = self.game.world.extract_character(who, Things::Go); //~ what-goes-together
    }
    fn planted_does_both(&mut self, who: CharacterId) {
        following::part(self, who);
        if let Ok((_, left)) = self.game.world.extract_character(who, Things::Go) {
            left.attackers.into_iter().for_each(|one| game::fight::stop(self, one));
        }
    }
}
