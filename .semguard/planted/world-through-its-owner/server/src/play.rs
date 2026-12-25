impl Play<'_> {
    fn planted_makes(&mut self, who: CharacterId, whom: CharacterId) {
        self.game.world.new_monster(planted(), planted()); //~ world-through-its-owner
        self.game.world.enter_player(planted()); //~ world-through-its-owner
        self.game.world.begins_to_hunt(who, whom, planted(), planted()); //~ world-through-its-owner
        self.game.world.lets_perish(planted(), 1); //~ world-through-its-owner
        crate::movement::come_into(self, who, planted());
    }
}
