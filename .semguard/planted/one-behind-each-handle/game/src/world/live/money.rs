impl World {
    fn planted_wound() {
        let _ = super::character::life::Life::from_save(-2, 0, crate::class::Levels::default()); //~ one-behind-each-handle
    let _ = super::character::life::Life::new(1, rules::position::Position::Standing.into(), 0, crate::class::Levels::default());
    }
    fn planted_other(&mut self, id: CharacterId, who: super::character::Who, new: super::Newcomer) {
        let (other, _) = super::character::Character::new(who, new); //~ one-behind-each-handle
        if let Some(is) = self.characters.get_mut(id) {
            *is = other;
        }
    }
    fn planted_item(&mut self, id: ItemId) {
        if let Some(is) = self.items.get_mut(id) {
            *is = super::item::Item::new(crate::world::number::ItemNumber(3022)); //~ one-behind-each-handle
        }
    }
    fn planted_swap(one: &mut super::Character, other: &mut super::Character) {
        std::mem::swap(one, other); //~ one-behind-each-handle
    }
}
// What is of one character, and no character.
fn planted_taken(all: &mut Vec<u8>) -> Vec<u8> {
    std::mem::take(all)
}
