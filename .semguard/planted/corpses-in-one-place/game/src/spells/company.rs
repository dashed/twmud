fn planted_corpse(world: &World, item: ItemId) -> bool {
    world.item(item).is_some_and(|item| {
        item.values[2] != 0 && crate::find::is_named(b"corpse", item.name.as_bytes()) //~ corpses-in-one-place
    })
}
// Whoever asks the item.
fn planted_asks_well(world: &World, item: ItemId) -> bool {
    world.item(item).is_some_and(|item| item.corpse().is_some())
}
// A key, and something that is called so.
fn planted_key(item: &Item) -> ItemNumber { ItemNumber(item.values[2]) }
fn planted_name(item: &Item) -> bool { crate::find::is_named(b"portal", item.name.as_bytes()) }
