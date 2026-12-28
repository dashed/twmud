
fn planted_offline_changes(world: &World, mut save: Writable) {
    let (copy, who) = super::enter::with_their_things(save.save(), item::to_look_at); //~ read-the-save
    if let Some(player) = copy.character(who) {
        save.keeps_effects(player.causes().effects()); //~ read-the-save
        Writable::keeps_effects(&mut save, player.causes().effects()); //~ read-the-save
    }
    let _ = write(world, save); //~ read-the-save
}

fn planted_complete_change(world: &World, save: Writable) {
    let _ = edited(world, save);
}
