
fn before_saving(players: &mut OfPlayers<'_>, name: &FileName, save: &game::player::ToWrite) {
    players.saved_equipment(name, save); //~ one-equipment-list
    let _ = players.files.write_equipment_list(name, save); //~ one-equipment-list
    let _ = Files::write_equipment_list; //~ one-equipment-list
    let _ = players.files.equipment_list(name);
}

fn before_delivery(players: &mut OfPlayers<'_>, pair: &game::player::saving::handover::Pair) {
    use game::player::saving::handover::PlayerFile;
    let (from, _) = pair.files();
    from.list_after_delivery(players); //~ one-equipment-list
    PlayerFile::list_after_delivery(from, players); //~ one-equipment-list
    let _ = from.god();
}
