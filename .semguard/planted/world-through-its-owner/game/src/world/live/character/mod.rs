impl World {
    fn planted_idle_in_the_world(&mut self, who: CharacterId) {
        let _ = self.hours_idle(who);
        self.clear_idle(who); //~ world-through-its-owner
        self.is_idle_for(who, 37); //~ world-through-its-owner
        let assign = crate::world::live::World::is_idle_for; //~ world-through-its-owner
        assign(self, who, 18);
    }
}
