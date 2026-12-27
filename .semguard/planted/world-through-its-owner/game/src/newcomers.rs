fn planted_early_delivery(world: &mut World, who: crate::world::live::CharacterId) {
    world.next_delivery(who, crate::world::live::Delivery::ToDump); //~ world-through-its-owner
}

fn planted_untimed(world: &mut World, item: Item, place: Place) {
    let _ = world.add_item(item, place); //~ world-through-its-owner
}
fn planted_curse(world: &mut World, who: CharacterId) {
    let _ = world.feels_the_eye(who); //~ world-through-its-owner
}

fn planted_quiet_trail(world: &mut World, who: crate::world::live::CharacterId) {
    let _ = world.follows_trail(who, None); //~ world-through-its-owner
    world.stops_hunting(who); //~ world-through-its-owner
    world.is_patient(who, 9); //~ world-through-its-owner
}
fn planted_accounts(world: &mut World) {
    world.count_property(true); //~ world-through-its-owner
    world.pawnshop_pays(1); //~ world-through-its-owner
}
