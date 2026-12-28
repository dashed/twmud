
fn planted_greeting<P>(play: &mut Play<'_, P>, during: &WhileDying<'_>) {
    let _ = play.death_program(during); //~ one-last-word
}
