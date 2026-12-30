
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

fn outside_the_save<S: crate::player::away::Saves>(world: &mut World, files: &mut S, save: &ToWrite) {
    let _writer = crate::last_corpse::transfer::prepare(world, files, save); //~ one-collection
}

fn without_writing(name: &crate::save::FileName) -> crate::save::Route<()> {
    crate::save::Route::written_together(name) //~ one-collection
}

fn outside_save_authority(
    draft: rules::install::authority::Draft,
    current: rules::install::authority::Current,
) {
    let _ = rules::install::authority::is_current(true, true, draft, current); //~ one-collection
    let _ = rules::install::authority::after_attempt(draft, rules::install::authority::Outcome::Unchanged); //~ one-collection
}
