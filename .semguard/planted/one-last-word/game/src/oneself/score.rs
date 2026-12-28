
fn planted_score(is: &crate::world::live::Character) {
    let _ = is.life().position(); //~ one-last-word
    let _ = is.life().hit_points(); //~ one-last-word
}
