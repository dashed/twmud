
fn before_saving(players: &mut OfPlayers<'_>, name: &FileName, save: &game::player::ToWrite) {
    players.saved_equipment(name, save); //~ one-equipment-list
    let _ = players.files.write_equipment_list(name, save); //~ one-equipment-list
    let _ = Files::write_equipment_list; //~ one-equipment-list
    let _ = players.files.equipment_list(name);
}
