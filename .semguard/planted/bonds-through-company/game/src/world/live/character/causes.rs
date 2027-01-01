// Planted mistake: calling `begin_charm` outside `game::world::live::character::company`.
impl EffectsMut<'_> {
    pub fn bypass(&mut self, effect: Effect) -> EffectId {
        self.begin_charm(effect) //~ bonds-through-company
    }
}
