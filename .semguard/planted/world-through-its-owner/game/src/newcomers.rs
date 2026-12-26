fn planted_untimed(world: &mut World, item: Item, place: Place) {
    let _ = world.add_item(item, place); //~ world-through-its-owner
}
fn planted_accounts(world: &mut World) {
    world.count_property(true); //~ world-through-its-owner
    world.pawnshop_pays(1); //~ world-through-its-owner
}
