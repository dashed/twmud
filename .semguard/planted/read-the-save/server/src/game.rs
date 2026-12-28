fn planted_read(world: &mut game::world::live::World, name: &game::session::Name, file: &[u8]) {
    let _ = game::save::read(file); //~ read-the-save
    let _ = game::player::away::read(world, name, file);
}

fn planted_menu(world: &mut game::world::live::World, save: &game::save::Save) {
    let _ = game::player::account(save); //~ read-the-save
    let _ = game::player::at_menu(world, save);
}
