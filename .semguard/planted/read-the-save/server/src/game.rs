fn planted_read(world: &mut game::world::live::World, name: &game::session::Name, file: &[u8]) {
    let _ = game::save::read(file); //~ read-the-save
    let _ = game::player::away::read(world, name, file);
}
