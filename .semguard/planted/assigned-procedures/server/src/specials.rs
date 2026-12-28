fn planted_item_procedure(world: &World, id: ItemId, item: &Item) {
    let _ = of_item(item); //~ assigned-procedures
    let _ = in_item(item); //~ assigned-procedures
    let _ = assigned_item(world, id);
}
