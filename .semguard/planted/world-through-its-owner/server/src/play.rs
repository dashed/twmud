impl Play<'_> {
    fn planted_makes(&mut self, who: CharacterId, whom: CharacterId) {
        self.game.world.new_monster(planted(), planted()); //~ world-through-its-owner
        self.game.world.enter_player(planted()); //~ world-through-its-owner
        self.game.world.begins_to_hunt(who, whom, planted(), planted()); //~ world-through-its-owner
        self.game.world.lets_perish(planted(), 1); //~ world-through-its-owner
        self.game.world.end_rites(who); //~ world-through-its-owner
        crate::movement::come_into(self, who, planted());
    }
    fn planted_does_all_but_save(&mut self, who: CharacterId, death: Unrewarded) {
        following::part(self, who);
        if let Ok((_, left)) = self.game.world.extract_unsaved(who, Things::Go) { //~ world-through-its-owner
            game::fight::stop_all(self, left.ends);
        }
        let _ = self.game.world.bury(death, planted(), planted()); //~ world-through-its-owner
    }
    // All the steps by hand, but not in their order: the followers are gone before they part.
    fn planted_does_it_by_hand(&mut self, who: CharacterId) {
        if let Ok((_, left)) = self.game.world.extract_character(who, Things::Go) { //~ world-through-its-owner
            following::part(self, who);
            game::fight::stop_all(self, left.ends);
        }
    }
    // Whoever has a mount is said to be on their feet, and cannot get off it.
    fn planted_stands_up(&mut self, who: CharacterId) {
        self.game.world.take_position(who, Position::Standing); //~ world-through-its-owner
        self.game.world.get_up(who);
        self.game.world.goes_down(who, Down::Sitting);
    }
    // The god is out of it, and nobody has told them.
    fn planted_lets_them_out(&mut self, who: CharacterId) {
        let _god = self.game.world.give_back(who); //~ world-through-its-owner
        let _ = game::leaving::leaves(self, Leaver::Monster(who));
    }
    fn planted_takes_out(&mut self, who: CharacterId, death: &Settled, laid: LaidOut, saved: Installed) {
        let _ = self.game.world.vanish(death, Things::Go); //~ world-through-its-owner
        let _ = self.game.world.let_go(laid, None); //~ world-through-its-owner
        let _ = self.game.world.extract_saved(who, saved); //~ world-through-its-owner
        let _ = game::leaving::leaves(self, Leaver::Monster(who));
    }
}
