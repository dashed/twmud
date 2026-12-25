fn planted_town(home: &game::world::live::player::Home) -> i32 {
    game::world::live::player::Home::as_saved(home) //~ home-in-one-place
}
