
fn is_dead(is: &crate::world::live::Character) -> bool {
    is.life().position() == Position::Dead.into() //~ one-last-word
}
