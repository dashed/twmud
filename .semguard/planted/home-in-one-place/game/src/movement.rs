fn planted_home(world: &World, who: CharacterId) -> Option<RoomId> {
    let town = world.player_of(who)?.home.as_saved(); //~ home-in-one-place
    world.find_room(RoomNumber(town.into()))
}
fn planted_asks_well(world: &World, who: CharacterId) -> Option<RoomId> {
    world.find_room(world.home_of(who)?)
}
// Something else that is saved.
fn planted_another(planted: &Planted) -> i32 { planted.as_saved_elsewhere() }
