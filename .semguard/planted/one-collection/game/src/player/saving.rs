
fn outside_letter_command(
    play: &impl Saving, who: CharacterId, item: ItemId, to: &crate::save::FileName,
) {
    let _ = Pair::with_posted_item(play, who, item, 0, to, Vec::new()); //~ one-collection
}

fn outside_a_winning_post(
    world: &mut World, who: CharacterId, item: ItemId, to: &crate::save::FileName,
) {
    crate::mail::sent(world, who, item, to); //~ one-collection
    let _ = world.place(item);
}
