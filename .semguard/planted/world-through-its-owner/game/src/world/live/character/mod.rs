impl World {
    fn planted_idle_in_the_world(&mut self, who: CharacterId) {
        let _ = self.hours_idle(who);
        self.clear_idle(who); //~ world-through-its-owner
        self.is_idle_for(who, 37); //~ world-through-its-owner
        let assign = crate::world::live::World::is_idle_for; //~ world-through-its-owner
        assign(self, who, 18);
    }

    fn planted_coins_in_the_world(&mut self, who: CharacterId) {
        self.records_coins(who); //~ world-through-its-owner
        let _ = self.coins_shown(who); //~ world-through-its-owner
        if let Some(Who::Shape(shape)) = self.characters.get_mut(who).map(|c| &mut c.who) {
            shape.coins_in_store.sets_stored_coins(10); //~ world-through-its-owner
        }
        let _ = crate::world::live::World::records_coins; //~ world-through-its-owner
        let _ = crate::world::live::World::coins_shown; //~ world-through-its-owner
    }
}
