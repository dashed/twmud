fn planted_untimed(world: &mut World, item: Item, place: Place) {
    let _ = world.add_item(item, place); //~ world-through-its-owner
}
