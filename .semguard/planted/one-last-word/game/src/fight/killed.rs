
fn planted_later_callback(during: &WhileDying<'_>) {
    let _ = during.death.who();
    let _ = WhileDying::new(during.death); //~ one-last-word
}
