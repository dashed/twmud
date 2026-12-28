
fn planted_home_of_waiting_body(save: &ToSave) -> i32 {
    save.player.home.as_saved() //~ home-in-one-place
}
fn planted_home_of_shape(save: &ToSave) -> i32 {
    save.home.map_or(0, |room| room.0 as i32)
}
